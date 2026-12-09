# Mission: 0850 IRC Fragment Mode Is Not RFC-0850 Conformant

> **Updated for RFC-0850 v2.0.0.** §9.1's header is now 20 bytes — a 16-byte
> `set_id` plus two `u16` fields — and carries no `envelope_hash`. The
> criterion below reading "`envelope_hash` is verified on reassembly" is struck:
> the hash was removed as redundant, because `canonicalize` routes every
> envelope through `DeterministicEnvelope::verify`, which recomputes
> `envelope_id` from the envelope's own fields and checks the Ed25519 signature
> over them. Integrity is unchanged; it is enforced one layer down. The
> header-size note below ("350 raw bytes, 474 characters") is also stale: with a
> 20-byte header a bare envelope needs 302 raw bytes, 404 characters — still one
> IRC line, so that conclusion is unchanged. The §9.1 struct quoted below is the
> pre-v2.0.0 shape and is kept as the historical record of the divergence.

> IRC declared `supports_fragmentation: true` and implemented a fragment wire format that diverged from RFC-0850 §9 in six ways, with no reassembly at all. **Resolved in `5f214d42d`** — the divergent format is removed and IRC now uses the §9.5 codec.

## Status

Open — the divergences are resolved; what remains is the record and two
follow-ups.

**Resolved in `5f214d42d`.** Both halves now use `dot::fragment_frame`:

- Send builds §9.5 frames sized against the channel's line budget.
- The listener passes raw line text through **undecoded** — decoding a
  fragment there is precisely what made fragments unreassemblable.
- `receive_messages` collapses completed sets through a `FrameReassemblyStore`
  before decoding `DOT/1/` text to wire bytes, so `canonicalize` is unchanged.

**The divergent format is removed, not kept alongside.** `encode_fragment` and
`DOT_FRAGMENT_PREFIX` are gone, `decode_message` no longer accepts `DOT/1/F:`,
and a test asserts it is not accepted. `split_message` was removed with its
seven tests: the substrate frames the envelope, and a dead splitter with
passing tests reads as coverage.

### A correction to this mission's own framing

The summary below says "Every fragmented envelope is therefore undeliverable."
That is true of the format but **misleading about IRC's exposure**, and the
correction matters for prioritisation: a bare 282-byte envelope fits **one**
IRC line. With the 68-byte §9.5 header it needs 350 raw bytes, which encodes to
474 characters inside a 488-character line budget. IRC was never one of the
four carriers that could not transmit, and its old fragment path was
**unreachable in practice**, because a bare envelope never exceeded its budget
and IRC drops the payload.

So the defect was conformance and latent breakage, not a carrier that could
not send. It was still worth fixing — the path was one payload-carrying change
away from emitting frames nothing could reassemble — but it was not an outage.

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

| #   | RFC-0850 requires                                            | IRC does                                                     | Evidence                                           |
| --- | ------------------------------------------------------------ | ------------------------------------------------------------ | -------------------------------------------------- |
| 1   | Wire mode `DOT/F/{base64_frag}` (§8.6)                       | `DOT/1/F:{i}/{n}:{base64}`                                   | `src/lib.rs:236`, `:572-579`                       |
| 2   | `envelope_id` in every fragment (§9.1, §9.2 rule 1)          | header is `i/n` only, and is **discarded**                   | `src/lib.rs:589` binds it to `_header`             |
| 3   | `envelope_hash` — BLAKE3-256 of the complete envelope (§9.1) | absent                                                       | no field anywhere in `src/`                        |
| 4   | Reassembly in `fragment_index` order (§9.2 rule 5, §9.3)     | no reassembly; each fragment is its own `RawPlatformMessage` | `src/lib.rs:1003-1004`, `:1026-1030`               |
| 5   | Timeout with partial-discard (§9.2 rules 3-4)                | absent                                                       | no buffer, no timeout, no per-sender map in `src/` |
| 6   | Fragment payloads are envelope bytes                         | **double base64**                                            | `src/lib.rs:1170`, `:1207`, `:1217`                |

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

- [x] IRC emits and parses RFC-0850 §9.1's `EnvelopeFragment`, carrying the
      set id, `fragment_index` and `fragment_total`, in the `DOT/F/` wire mode
      §8.6 names. Now via `dot::fragment_frame`, whose layout RFC-0850 §9.5
      fixes normatively. (Pre-v2.0.0 this read "carrying `envelope_id`,
      `fragment_index`, `fragment_total` and `envelope_hash`"; the hash is
      gone and the id is truncated to a 16-byte set id.)
- [x] Reassembly discards partial state on timeout (§9.2 rule 4), through
      `FrameReassemblyStore`.
- [x] Reassembly concatenates in `fragment_index` order and is deterministic
      (§9.2 rule 5, §9.3).
- [x] Concurrent fragmented envelopes from the **same sender** are kept apart —
      the store is keyed by set id, and a test interleaves two envelopes
      to prove a store ignoring it would corrupt both.
- [ ] ~~`envelope_hash` is verified on reassembly.~~ **Withdrawn in v2.0.0.**
      The hash is removed as redundant — `canonicalize` routes every envelope
      through `verify`, which recomputes `envelope_id` and checks the Ed25519
      signature, a strictly stronger check of the same property. Integrity is
      unchanged; it is enforced one layer down. What replaces it at this layer
      is a refusal of any complete set shorter than an envelope, which is the
      only structural check the codec can make.
- [x] `supports_fragmentation` now describes what the send path does.
- [ ] A **round-trip test through the real send and receive paths**, not only
      through the substrate. The test in `5f214d42d` drives
      `frame_envelope` → `reassemble_batch` → `decode_message`, which proves
      the codec but not that the listener and `send_raw_line` carry it. Both
      halves are exercised in isolation, so a break in the wiring between them
      would not be caught.
- [ ] A **multi-message interleave test at the adapter level**, for the same
      reason: the substrate covers interleaving, the adapter does not.
- [ ] A **configurable timeout** with §9.2 rule 3's bounds (default 30s, min
      5s, max 300s). `FrameReassemblyStore::new` uses the 30s default and
      `with_limits` takes an explicit value, but nothing enforces the 5s floor
      or the 300s ceiling.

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

### The timeout criterion has landed (2026-12-09)

`IrcConfig` now carries `reassembly_timeout_secs`, defaulting to 30 when
absent. `IrcConfig::validate` **refuses** a value outside RFC-0850 §9.2 rule
3's 5s-to-300s bounds rather than clamping it, so an operator who configures
1s is told rather than quietly given 5s. `IrcAdapter::new` clamps as a
backstop, because it cannot fail.

Both bounds are enforced on every construction path, and both were checked in
the failing direction: removing the validation fails the refusal test, and
removing the clamp fails the clamp test.

The adapter previously built its store with the default and offered no
configuration hook, so the criterion's note that "nothing enforces the 5s
floor or the 300s ceiling" is now addressed.

The mission's two other open criteria are untouched: the adapter-level round
trip through the real send and receive paths, and the adapter-level
multi-message interleave. The mission's status is unchanged.

### The two adapter-level criteria have landed (2026-12-09)

Both remaining criteria are tests, and both now exist at the adapter level.

- `a_fragmented_envelope_round_trips_through_the_real_send_and_receive_paths`
  drives `send_message` → `send_raw_line` → the listener → a socket → the
  listener → the inbound channel → `receive_messages` → reassembly → decode.
  The codec test above drives the substrate directly; this one joins the two
  halves with a real socket, which is what the criterion said was missing.
- `two_interleaved_fragmented_envelopes_stay_apart_at_the_adapter` has the
  server hold every line until both envelopes have been written and then echo
  them interleaved, so the adapter's listener sees frame 0 of A, frame 0 of B,
  frame 1 of A, and so on — all from one sender.

Fragmentation is forced by a channel name long enough that a bare envelope no
longer fits one line, and both tests assert the frame count is at least two, so
neither can pass on the single-frame path.

**Checked in the failing direction, each mutation introduced separately:**

- `receive_messages` bypasses the reassembly store — both fail, six messages
  where one is expected and twelve where two are;
- the store keys every frame under one set id, which is what keying by sender
  alone would do — the round trip still passes and **only** the interleave test
  fails, one message where two are expected. That is the discriminating
  mutation this mission asked for: a sender-keyed buffer passes a
  single-message round trip and corrupts interleaved traffic.

57 adapter tests pass, and `fmt` and `clippy` are clean on the crate. The
mission's status is unchanged.

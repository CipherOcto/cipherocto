# Mission: 0850 LoRa Drops Every Frame It Transmits

> **Resolved in `eaf99633b`.** The listener now accepts both `DOT/1/` and
> `DOT/F/` lines and passes the raw text through **undecoded**, following the
> IRC precedent; `receive_messages` collapses fragment sets through a bounded
> `FrameReassemblyStore` and then decodes the resulting `DOT/1/` frame, so
> `canonicalize` is unchanged. The prefix gate is extracted into `accepts_line`
> so it is testable without a serial device — without that, the receive-path
> tests would still pass if the gate were reverted, because they push into the
> channel directly. The listener's line buffer is bounded at 4096 bytes.

> LoRa's send path emits `DOT/F/` fragments through the shared codec, but its serial listener accepts only lines beginning `DOT/1/`. **Every frame LoRa transmits is silently discarded on receive.**

## Status

Open.

## Correction — what has landed since this was filed (2026-12-09)

Verified by reading `crates/octo-adapter-lora/src/lib.rs` at `8bd26ef43`. Every
acceptance criterion below has landed; the `## Status` line above still reads
"Open." and the four checkboxes are unticked, so a reader trusting the filename
would redo finished work.

**Claims that no longer hold.**

- "LoRa can transmit and cannot receive." The gate is
  `accepts_line` (`crates/octo-adapter-lora/src/lib.rs:182`), which accepts
  `DOT_PREFIX` **and** `fragment_frame::FRAGMENT_FRAME_PREFIX`, and is called at
  `:228` passing the trimmed line through **undecoded**.
- "There is … no reassembly store anywhere in the crate." The adapter holds
  `reassembly: Mutex<fragment_frame::FrameReassemblyStore>` (`:102`, constructed
  at `:113`) and `receive_messages` (`:327`) collapses fragment sets through it
  before decoding.
- "The listener's `line_buf` grows without limit." It is bounded by
  `MAX_LINE_BYTES = 4096` (`:86`) and the partial line is dropped at `:244` with
  a message.
- "The existing tests call `frame_envelope` directly." There are now receive-path
  tests: `frames_from_the_send_path_reassemble_on_the_receive_path` (`:684`),
  `an_incomplete_fragment_set_is_not_emitted` (`:713`),
  `a_whole_dot1_line_still_decodes` (`:734`), `two_envelopes_do_not_mix` (`:752`).
- The commit the banner names exists: `eaf99633b` "Give LoRa the receive half its
  send path needs".

**What remains open.** Nothing in the acceptance criteria. The lifecycle move
out of `missions/open/` is a human's, so this file stays where it is.

**Not verified.** I did not run the crate's tests.

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — **§8.5 Carrier-Specific
Fragmentation**, **§8.6 Payload Encoding** (`DOT/F/`), **§9.5 Fragment Wire
Layout and Frame Budget**.

## Dependencies

None blocking. Adopted the codec in `a38bf1e82`; this mission is the receive
half that adoption missed.

## Summary

LoRa is one of the four carriers whose ceiling sits below a fixed frame length,
so it must fragment. Its send path does, correctly, through the shared codec:

```rust
// crates/octo-adapter-lora/src/lib.rs:236
let frames = fragment_frame::frame_envelope(...)
```

Its receive path does not accept what that produces:

```rust
// crates/octo-adapter-lora/src/lib.rs:61
const DOT_PREFIX: &str = "DOT/1/";

// crates/octo-adapter-lora/src/lib.rs:180 — inside serial_listener
let trimmed = line.trim();
if trimmed.starts_with(DOT_PREFIX) {
    if let Ok(payload) = LoraAdapter::decode_message(trimmed) { ... }
}
```

A `DOT/F/` line does not start with `DOT/1/`, so it falls through the `if` and
is dropped. There is no `else`, no log, and no reassembly store anywhere in the
crate. **LoRa can transmit and cannot receive.**

This is a self-inconsistency, not an untested path: the two halves were changed
in different commits and neither one reads the other. It is also invisible to
the crate's own test suite, which drives the codec directly rather than through
`serial_listener`.

### Why it matters beyond LoRa

LoRa is the tree's only duty-cycle-constrained carrier (rate limit 1/s, 9600
baud). A link that silently discards every frame it sends reports no error to
the caller — `send_message` returns a receipt — so a deployment would see
successful delivery and an empty inbound channel.

## Acceptance Criteria

- [ ] `serial_listener` accepts `DOT/F/` lines and feeds them to a
      `FrameReassemblyStore`, emitting a reassembled `DOT/1/` message, so
      `canonicalize` is unchanged.
- [ ] A **round-trip test through the real send and receive paths**, not only
      through the codec. The existing tests call `frame_envelope` directly; a
      break between the listener's prefix gate and the codec would not be caught.
- [ ] A frame that is neither `DOT/1/` nor `DOT/F/` is passed through or
      dropped **deliberately**, with a stated choice. Today it is dropped by an
      `if` with no `else`, which reads as an oversight rather than a decision.
- [ ] The listener's line buffer is bounded. `line_buf` (`:169`) grows without
      limit until a `\n` arrives, so a peer that never terminates a line grows
      it without bound.

## Must Not Happen

- **Do not fix this by widening `DOT_PREFIX` to match both forms** or by
  accepting any `DOT` prefix. The prefix gate is what distinguishes a DOT frame
  from serial noise; a frame's form must be recognised, not guessed.
- **Do not decode a fragment in the listener.** IRC's `5f214d42d` is the
  precedent: the listener passes raw text through undecoded, because decoding a
  fragment before reassembly is exactly what makes fragments unreassemblable.
- **Do not reassemble without a store.** `envelope_id`/set id grouping, the
  §9.2 timeout and the pending bound all live in `FrameReassemblyStore`; a
  local map would drop those properties.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Verified

Read before filing: `DOT_PREFIX` and its two uses (`:61`, `:123`, `:180`), the
send path (`:236`), `decode_message` (`:112-127`), `canonicalize` (`:296`),
`capabilities()` (`:321`), and the listener's line handling (`:166-196`).

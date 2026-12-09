# Mission: 0850 Adapters Diverge on the Wire Encoding of a Whole Message

> **The convention is decided: `RawPlatformMessage.payload` is always decoded
> message bytes.** Recorded at `5c513b94a` so the adoption work is claimable
> rather than blocked on an open choice.
>
> **Why this side.** §9.5's requirement — "An adapter MUST emit a reassembled
> message as a `DOT/1/` frame, so that `canonicalize` verifies it through the
> path that already exists rather than a second one" — fixes the frame at the
> **reassembly boundary**, not at the `RawPlatformMessage` boundary. The two
> options are therefore not symmetric: under "decoded bytes", that MUST is
> satisfied by decoding after reassembly, which is what LoRa
> (`src/lib.rs:332-341`) and IRC (`src/lib.rs:1197-1211`) already do; under
> "always a frame", `canonicalize` gains a second parse path in every adapter
> and the binary carriers must wrap bytes they have no reason to wrap. Ten
> adapters already decode before `canonicalize`, including all five that
> fragment, so this is the dominant existing behaviour rather than a new one.
>
> **What it costs.** Every adapter in groups B, C, D, F and G of the measured
> classification moves its decode from `canonicalize` into `receive_messages`.
> That is mechanical, and it removes the three sniffers (`webrtc`, `p2p`,
> `quic`) by construction rather than by prohibition.
>
> **What it does not settle.** The `DOT/2/` path's payload is a *reference*, not
> bytes — today it lives in `metadata["document_id"]`, a convention with one
> implementor. The convention note above must state where a reference lives
> before this is complete.
>
> **Measured correction to this mission's own count.** The classification below
> says four receive-side conventions and RFC-0850 §8.6 says five. Reading all
> twenty-five `canonicalize` bodies finds **seven** mechanically distinct
> behaviours: raw wire bytes; `DOT/1/` text decoded in `canonicalize`; bare
> base64 with no prefix (telegram); sniffed raw-or-text (`webrtc`, `p2p`,
> `quic`); `envelope_wire ‖ payload` via `from_wire_prefix` (`udp`, `tcp`);
> metadata-dispatched on `metadata["dot_mode"]` (whatsapp); and `DOT/2/` text
> refused in `canonicalize` (`matrix-sdk`, `telegram-mtproto`). The adoption
> work should be planned against seven, not four.

> Four receive-side payload conventions and two base64 alphabets coexist across twenty-five adapters, so `canonicalize` is not interchangeable between them and no single frame codec can be shared.

## Status

Open.

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — **§8.6 Payload
Encoding** (`DOT/1/{base64}`, `DOT/2/{msg_id}`).

## Dependencies

None blocking. The universal framing entry point `frame_message` now exists in
`dot::fragment_frame` (RFC-0850 v2.0.0 §8.6); this mission is the adoption work
that makes it real.

## Summary

RFC-0850 v2.0.0 §8.6 states that a message is `envelope_wire || payload`, and
that an adapter MUST obtain its frames from `frame_message` rather than
constructing one. The tree does neither, and the divergence is not one adapter
being wrong — it is four conventions that grew independently.

### The four receive-side conventions

`RawPlatformMessage.payload` holds:

| Convention | Adapters |
| --- | --- |
| Raw envelope wire bytes | bluetooth, lora, irc, nostr, p2p, webhook, quic, tcp, udp, whatsapp-native |
| `DOT/1/`-prefixed text | discord, slack, matrix, matrix-sdk, reddit, signal, wechat, qq, lark, dingtalk, telegram-mtproto, twitter, bluesky |
| **Bare base64, no prefix** | telegram |
| `DOT/2/{token}` text | whatsapp, telegram-mtproto document path |

Some `canonicalize` implementations strip a prefix and some do not, so no
shared canonicalisation is possible: a `RawPlatformMessage` from one adapter is
not readable by another's logic.

### Two base64 alphabets for the same payload

`octo-adapter-nostr` encodes with **padded STANDARD** base64 and no `DOT/1/`
prefix:

```rust
// crates/octo-adapter-nostr/src/lib.rs:575-578
fn base64_encode(data: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(data)
}
```

`octo-adapter-telegram` encodes with **URL-safe unpadded** base64 and no prefix
either, while its own doc comment claims otherwise:

```rust
// crates/octo-adapter-telegram/src/envelope.rs:27-31
/// Encode an envelope as base64 with DOT prefix.
pub fn encode_envelope(envelope_bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(envelope_bytes)
}
```

The comment says "with DOT prefix"; the body emits none. RFC-0850 §8.6 names
`DOT/1/{base64}` in URL-safe unpadded base64, so Nostr and Telegram are each
non-conforming in a different direction, and Telegram's own documentation
contradicts its code.

### Why this is a framing problem, not a tidiness problem

`frame_message` returns `DOT/1/` frames. An adapter that emits bare base64, or
padded standard base64, cannot consume it — so universal framing is not
adoptable until the encoding convention is one convention. The same applies on
receive: `reassemble_batch` emits `DOT/1/`, which a bare-base64 `canonicalize`
will reject.

## Acceptance Criteria

- [ ] Every adapter's whole-message encode path produces `DOT/1/{base64}` in
      URL-safe unpadded base64, or `DOT/2/` where a native upload is used, and
      **no adapter emits a bare or differently-padded base64 body**.
- [ ] `RawPlatformMessage.payload` has **one stated convention** across all
      adapters — either always the decoded message bytes, or always a
      `DOT/1/` frame — and every `canonicalize` agrees. The choice must be
      recorded, not left to each adapter.
- [ ] Telegram's `encode_envelope` doc comment is corrected to match its body,
      or the body is corrected to match the comment. A comment asserting a
      prefix the code does not emit is a defect in itself.
- [ ] Nostr's padded STANDARD base64 is replaced by the RFC's URL-safe unpadded
      form, with a test that a standard-alphabet body is refused.
- [ ] A test asserts that `frame_message` output is accepted by **every**
      adapter's receive path, so adoption cannot regress silently.

## Must Not Happen

- **Do not add a per-adapter "which convention is this?" sniffing layer.** The
  prefix is the wire contract; a receiver that tries every decoding until one
  parses is how ambiguous wire formats become permanent.
- **Do not keep two alphabets for compatibility.** The tree is pre-production
  and owes no compatibility guarantee; two encodings of the same payload is the
  defect, not the baseline.
- **Do not fix this adapter by adapter without settling the convention first.**
  Twenty-five independent edits will produce a twenty-sixth convention.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Verified

Read before filing: Nostr `base64_encode`/`base64_decode`
(`crates/octo-adapter-nostr/src/lib.rs:575-582`) and its send path (`:399`);
Telegram `encode_envelope` and `decode_envelope`
(`crates/octo-adapter-telegram/src/envelope.rs:27-65`); and the `canonicalize`
body of each of the twenty-five adapters, classified by whether it strips a
`DOT/1/` prefix before base64-decoding.

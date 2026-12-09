# Mission: 0850 Matrix-SDK Emits a DOT/1 Frame Its Own Decoder Cannot Parse

> **Resolved in `f0075b506`.** The oversize path now emits §8.6's
> `DOT/2/{content_uri}` rather than a `DOT/1/` frame wrapping a URI, and
> `receive_messages` surfaces that reference with the token in
> `metadata["document_id"]` — where `CapabilityReport`'s
> `supports_receive_fragments` convention says a receiver will look for it.
> `download_media` already resolved an mxc URI, so the path is now symmetric.
> `canonicalize` refuses a `DOT/2/` payload with an error naming
> `download_media`, and `supports_receive_fragments` is `true`.
>
> **The end-to-end round-trip criterion stays open.** The three tests pin the
> invariant and the refusal, but none drives upload, reference, receive,
> download and verify against a homeserver.

> The oversize path builds `DOT/1/{mxc:// URI}` — a `DOT/1/` frame whose body is a URI rather than base64 — and the receive path never reads the `m.file` event that carries it. The media path is send-only and undecodable.

## Status

Open.

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — **§8.6 Payload
Encoding** (`DOT/1/{base64}`, `DOT/2/{msg_id}`), **§9.4 Dual-Mode Transport**.

## Dependencies

None blocking.

## Summary

When an envelope exceeds the adapter's ceiling, `octo-adapter-matrix-sdk`
uploads it as media and then posts a text event referencing the upload:

```rust
// crates/octo-adapter-matrix-sdk/src/lib.rs:1022-1025
let content = RoomMessageEventContent::text_plain(format!(
    "DOT/1/{}",
    response.content_uri.as_str()
));
room.send(content).await
```

`content_uri` is an `mxc://` URI, not base64. The result is a frame that
**claims the `DOT/1/` text form and carries something else** — the one thing a
prefix-based wire format cannot tolerate, because a receiver decides how to
decode by reading the prefix.

The adapter's own decoder rejects it:

```rust
// receive path, crates/octo-adapter-matrix-sdk/src/lib.rs:1148-1151
// only MessageType::Text is read, and decode_envelope(&text.body) is called
```

`decode_envelope` strips `DOT/1/` and base64-decodes, so an `mxc://` body fails.
And because `receive_messages` accepts only `MessageType::Text`, the `m.file`
event that actually holds the bytes is **never surfaced at all**. The path is
therefore broken in both directions: what is sent cannot be decoded, and what
would be decodable is never received.

Note this is reachable only above 65536 bytes, and a bare envelope is 282 — so
it is latent rather than active today. It becomes active the moment the message
carries a mesh payload, which RFC-0850 v2.0.0 §8.6 now states it does.

### The correct form already exists

RFC-0850 §8.6 defines `DOT/2/{msg_id}` for exactly this case: a native upload
reference, with a mandatory fallback to the universal frames. `octo-adapter-telegram-mtproto`
and `octo-adapter-whatsapp` both implement it. Matrix-SDK invented a third
thing instead.

## Acceptance Criteria

- [ ] The oversize path emits `DOT/2/{msg_id}` per §8.6, or — if Matrix's
      `m.file` event is to carry the reference — a form that is not `DOT/1/`.
      A frame MUST NOT claim a prefix whose body it does not satisfy.
- [ ] `receive_messages` surfaces the media/file event so the reference can be
      resolved through `download_media`, making the path symmetric.
- [ ] A **round-trip test** covering the oversize path end to end: upload,
      reference, receive, download, verify. Today neither half is exercised
      together.
- [ ] A test asserting that a `DOT/1/` frame whose body is not base64 is
      **refused**, so the invariant is enforced rather than assumed.

## Must Not Happen

- **Do not fix this by making `decode_envelope` accept a URI body.** The
  prefix is the wire contract; a decoder that accepts anything after `DOT/1/`
  makes the prefix meaningless for every adapter.
- **Do not fix this by leaving the oversize path send-only.** A path that can
  deliver and cannot receive is a regression the moment payloads are carried.
- **Do not change `DOT/2/`'s meaning to accommodate Matrix.** Two adapters
  already implement it; the defect is here, not in the format.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Verified

Read before filing: the oversize branch (`crates/octo-adapter-matrix-sdk/src/lib.rs:1005-1030`),
`receive_messages`' event filter (`:1083-1168`, `MessageType::Text` at `:1148`),
`canonicalize` (`:1178`), `capabilities()` (`:1202-1204`), and
`decode_envelope`'s prefix-then-base64 behaviour.

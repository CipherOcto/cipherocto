# Mission: 0850 Adapters Drop the Mesh Payload

> 23 of the 25 adapter crates discard the mesh payload on the send side, so they can only ever carry an envelope. This mission makes them carry the payload RFC-0850's Raw-mode wire contract already says they carry.

## Status

Open

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — §8.8 Raw mode, whose
wire contract is that `RawPlatformMessage.payload` is
`[DeterministicEnvelope wire bytes][mesh payload]`.

## Dependencies

None blocking. This mission may be claimed independently of the node-path plan
and of the ORR cluster.

## Summary

### The measured gap

`PlatformAdapterBridge` sets `payload_hash` from the **real** mesh payload
(`octo-transport/src/adapter_bridge.rs:80`), and `PlatformAdapterPoller` slices
the mesh payload off the tail of `RawPlatformMessage.payload` and refuses the
frame when the hash does not match
(`octo-transport/src/adapter_poller.rs:116-141`).

Only **two** of the 25 adapter crates append that payload:

| Adapter | Send | Receive |
| --- | --- | --- |
| `octo-adapter-tcp` | `src/lib.rs:154-164` | `src/lib.rs:128-137` |
| `octo-adapter-udp` | `src/lib.rs:113-135` | `src/lib.rs:84-91` |

(`quota-router-core`'s `InMemoryChannelAdapter` also carries it —
`src/node/testing/in_memory_adapter.rs:78-83` — but it is a test adapter, not
one of the 25.)

The other **23** bind the payload to `_payload` in `send_message` and never put
it on the wire. Fourteen of them still produce inbound frames, and those frames
can only ever be envelope-only:

`discord :305`, `slack :174`, `matrix :274`, `matrix-sdk :944`,
`signal :128`, `lora :236`, `nostr :380`, `webhook :294`, `p2p :253`,
`quic :836`, `irc :1162`, `whatsapp :2958`, `telegram :284`,
`telegram-mtproto :796`, plus `bluetooth :201` and `webrtc :120` which never
yield an inbound frame at all.

Seven more never receive at all — `bluesky :239-246`, `lark :220-225`,
`qq :207-212`, `wechat :213-218`, `dingtalk :204-211`, `twitter :197-203`,
`reddit :252-258` all return `Ok(vec![])`. **These are not all the same thing,
and three of them are not gaps:**

- `bluesky :243-244`, `twitter :201`, `reddit :256-257` each carry an explicit
  `// TODO: Implement polling of <named API>` and, for bluesky, "For now, return
  empty (outbound-only)". They are declared outbound-only stubs with a named
  follow-up.
- `dingtalk :208-210` is **not** a gap: "DingTalk pushes messages via webhook
  callback. This is handled by the gateway's HTTP server." Its inbound path
  arrives outside `receive_messages`.
- `wechat :217`, `qq :211`, `lark :224` return `Ok(vec![])` with **no comment at
  all**. Those three are the unexplained ones.

**Only two of the 23 explain themselves.** `telegram :281-283` and
`telegram-mtproto :793-795` both say the adapter forwards the envelope and
"does not separately serialise the payload bytes onto the wire; payload handling
is tracked as a follow-up." The other 21 carry a bare `_payload` binding and no
comment at all.

### Why this is not a live defect today

`PlatformAdapterPoller` is constructed in exactly one non-test place:
`crates/quota-router-cli/src/commands.rs:262,315`, wrapping `TcpAdapter`. TCP
is one of the two adapters that does carry the payload, so the poller's
payload-hash check passes. The four other construction sites are in
`octo-transport/src/adapter_poller.rs` and all use `FixedAdapter`.

**That is a wiring accident, not a property anything enforces.** Wire any of
the fourteen frame-producing adapters to a poller and every payload-bearing
frame from a `PlatformAdapterBridge` sender is refused: the poller slices an
empty tail, computes `blake3(b"")`, and does not match the hash the bridge
computed over the real payload. Such an adapter could pass only frames whose
sender deliberately hashed the empty string.

The refusal is fail-closed, which is the right direction — but it is silent
beyond a `tracing::warn!`, so the failure mode is "the mesh quietly stops
delivering", not "an error surfaces".

### Two adapters need more than an encode path

**IRC fragments the envelope and never reassembles it.** The listener accepts
both `DOT_PREFIX` and `DOT_FRAGMENT_PREFIX` (`src/lib.rs:1003`) and decodes each
line independently with `decode_message` (`:1004`), which strips `DOT/1/F:` and
**discards the `i/n` header** (`:586-592`, bound to `_header`). Each fragment is
pushed as its own `RawPlatformMessage` (`:1026-1030`). There is no reassembly
buffer, no `total` accumulator, and no per-sender fragment map anywhere in
`src/` — the only fragment code is `encode_fragment` (`:572-579`),
`decode_message` (`:582-592`) and the outbound chunk loop (`:1215-1221`). The
word "reassembl" appears only in a unit test (`:2107-2109`).

So a multi-fragment envelope arrives as N sub-envelope blobs, each of which
`canonicalize` (`:1254-1264`) rejects as a parse error. **Fragmented envelopes
are currently undeliverable on IRC**, and that is true independently of the
payload question — the envelope itself is what gets fragmented.

**Telegram's decoder hard-rejects a payload.** `decode_envelope`
(`crates/octo-adapter-telegram/src/envelope.rs:45-56`) base64-decodes and then
refuses anything that is not exactly `ENVELOPE_WIRE_LENGTH` (282) bytes. An
inbound frame can therefore never be `282 + n`, so its inbound path must change
too, not only its send path.

## Acceptance Criteria

- [ ] Every one of the 25 adapter crates writes the mesh payload after the
      envelope bytes in `send_message`, and returns the full
      `[envelope][payload]` in `RawPlatformMessage.payload` from
      `receive_messages`.
- [ ] **A round-trip test per adapter**: a payload sent through
      `PlatformAdapterBridge`, encoded by the adapter, received by the adapter,
      and run through a `PlatformAdapterPoller`, is **admitted** (the
      payload-hash check passes) and the dispatched payload equals the original
      byte-for-byte.
- [ ] **A discovery-based gate** in
      `crates/octo-cli/tests/security_regressions.rs`, in the shape of
      `m15_every_adapter_canonicalize_verifies_the_envelope`, that discovers
      every adapter file and fails on any whose `send_message` binds the payload
      to `_payload` or otherwise does not put it on the wire. A property nothing
      checks is not a property.
- [ ] IRC reassembles fragments before yielding a `RawPlatformMessage`, keyed by
      sender and fragment id, using the `i/n` header it currently discards; a
      multi-fragment envelope reassembles and `canonicalize` accepts it.
- [ ] Telegram and telegram-mtproto accept an inbound frame of `282 + n` bytes
      and split it, rather than rejecting anything that is not exactly 282.
- [ ] The poller's payload-hash check is **not** relaxed to accommodate any
      adapter.

### Why the round-trip criterion is not optional

"Every adapter carries the payload" can be satisfied by an adapter that hashes
the payload and then does not transmit it, or transmits it in a place the
receiver does not read. Only a round-trip through the bridge, the adapter, and
the poller proves the property. The mission `0009-cf` records what a vacuous
acceptance criterion costs: its wiring criterion had **zero paths to satisfy**,
so an implementer could tick it by doing nothing.

## Must Not Happen

- **Do not relax the poller's payload-hash check.** It is the control RFC-0850's
  threat table names for a tampered payload, and it is the only thing that
  turned this gap into a fail-closed refusal rather than a silent truncation.
- **Do not satisfy the criterion by declaring the limitation.** A rationale
  comment at each `_payload` site was the alternative considered and rejected:
  it makes the gap visible without closing it.
- **Do not make an adapter "carry" a payload it does not transmit.** The bridge
  hashes the real payload, so a partial fix fails closed and silently.
- **Do not treat the seven `Ok(vec![])` adapters as already correct.** They do
  not receive at all, which is a separate gap from dropping the payload on send.
  Three of them declare the limitation and one is genuinely handled elsewhere,
  but `wechat`, `qq` and `lark` do neither — an unexplained empty return is the
  same shape as the bare `_payload` bindings this mission exists to remove.

## Sub-missions

23 adapters is not one claimable unit. This mission settles the shared contract
and the two adapters that need more than an encode path; the remainder should be
split by transport shape:

- text-frame carriers (discord, slack, matrix, matrix-sdk, signal, irc)
- base64/content carriers (nostr, telegram, telegram-mtproto, whatsapp)
- binary/stream carriers (quic, p2p, webhook, lora)
- receive-only gaps (bluesky, lark, qq, wechat, dingtalk, twitter, reddit,
  bluetooth, webrtc)

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### The count was corrected after the question was asked

An earlier sweep recorded this as "3 of 25 adapters carry a payload". The
measured figure for the **send** side is that only **tcp and udp** carry it
among the 25 adapter crates — 23 drop it — with `quota-router-core`'s
in-memory adapter as a non-crate third. The inbound-only framing ("3 of 25
carry a payload") understated it.

### What is verified and what is not

Verified from each adapter's own `send_message` signature and encode path. **Not
verified, and not verifiable from this tree:** whether a foreign or third-party
sender on one of these platforms appends payload bytes we cannot observe. For
those the inbound classification is unknown, and a round-trip test against a
real platform session is the only way to settle it.

### Related, and deliberately not in scope

`octo-adapter-irc`'s missing fragment reassembly is listed above because IRC
cannot carry payloads without it. If it is filed as its own mission instead,
this one should depend on it rather than duplicate it.

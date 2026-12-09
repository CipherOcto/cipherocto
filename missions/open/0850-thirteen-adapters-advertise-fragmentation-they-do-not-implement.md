# Mission: 0850 Thirteen Adapters Advertise Fragmentation They Do Not Implement

> RFC-0850 §9 defines one fragment structure and one reassembly contract. Thirteen adapters set `supports_fragmentation: true`; exactly one of them implements anything resembling it, and that one is not conformant.

## Status

Open

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — **§8.6 Payload
Encoding** (mode selection, which reads `capabilities.supports_fragmentation`
indirectly through `max_text_bytes`) and **§9 Envelope Fragmentation** (§9.1
Fragment Structure, §9.2 Fragmentation Rules, §9.3 Deterministic Reassembly).

## Dependencies

None blocking.

## Summary

### The measured overclaim

Thirteen adapter crates declare `supports_fragmentation: true`:

`bluesky :288`, `discord :417`, `irc :1277`, `matrix-sdk :1202`,
`matrix :422`, `p2p :347`, `qq :253`, `quic :947`, `slack :263`,
`telegram-mtproto :1014`, `telegram :516`, `twitter :245`, `wechat :259`.

**Twelve of the thirteen contain no fragment implementation at all** — zero
occurrences of `EnvelopeFragment`, `encode_fragment`, or any reassembly symbol:

| Adapter | Declares | `fragment` mentions | Implementation symbols |
| --- | --- | --- | --- |
| `irc` | `true` | 17 | 5 — and not RFC-conformant |
| `quic` | `true` | 7 | 0 — see below |
| `slack` | `true` | 3 | 0 |
| `matrix`, `matrix-sdk` | `true` | 1–2 | 0 — comment says "Via media upload" |
| `bluesky`, `p2p`, `qq`, `twitter`, `wechat` | `true` | 2 | 0 |
| `discord` | `true` | 1 | 0 |
| `telegram`, `telegram-mtproto` | `true` | **0** | 0 |

`telegram` and `telegram-mtproto` declare the capability and contain the word
"fragment" **nowhere else in the crate**.

### Why the flag is load-bearing, not decorative

RFC-0850 §8.6's mode selection is deterministic and reads the capability
report:

```text
- If capabilities.supports_raw_binary          → RAW/{binary}
- If payload.len() <= max_text_bytes            → DOT/1/{base64}
- If payload.len() > max_text_bytes && supports_upload → DOT/2/{msg_id}
- If payload.len() > max_text_bytes && !supports_upload → DOT/F/{fragment}
```

A caller that trusts `supports_fragmentation: true` may send a payload larger
than `max_text_bytes` on an adapter with no upload path, expecting the adapter
to fragment it. On all twelve of these adapters the payload is instead dropped
or the frame is refused. The flag is the adapter's own statement about what it
can do, and it is wrong.

### The two that need careful reading

**QUIC** is not a bare overclaim, and that makes it worse rather than better.
It defines `FRAME_TYPE_FRAGMENT: u16 = 0x0002` (`src/lib.rs:52`) and accepts
that frame type on the receive path alongside `FRAME_TYPE_ENVELOPE`
(`:378`). But it then handles both **identically**: it reads the frame payload
and yields it as a standalone `RawPlatformMessage` (`:449-450`), with no
reassembly buffer anywhere. A fragment frame is treated as a complete message.

The replay key makes the consequence explicit — `DeterministicEnvelope::from_wire_bytes(&payload)`
is attempted, and on failure the code falls back to `blake3::hash(&payload)`
with the comment *"Not a full envelope (e.g. a FRAGMENT frame)"* (`:395-402`).
So QUIC **knows** it is receiving something that is not an envelope, and
forwards it anyway. It is then `canonicalize` that rejects it.

**Matrix and matrix-sdk** declare `supports_fragmentation: true` with the
comment `// Via media upload` (`:422`, `:1202`). Media upload is §8.6's
`DOT/2/{msg_id}` native mode, which is a **different** mode from §9
fragmentation, gated by `supports_upload` rather than by
`supports_fragmentation`. Whether that comment is a defensible reading of the
flag or a conflation of two modes is a judgement for the RFC owner — it is
recorded here rather than decided.

### The one that implements something

`octo-adapter-irc` is the only adapter with fragment code, and its format
diverges from §9 in six ways — wrong wire mode, no `envelope_id`, no
`envelope_hash`, no reassembly, no timeout, and a double base64 that makes
reassembly alone insufficient. That is owned by
`missions/open/0850-irc-fragment-mode-is-not-rfc-0850-conformant.md`.

### The honest counter-example

`octo-adapter-lora` — which RFC-0850's own §8.5 table lists as "**Mandatory**
fragmentation, duty-cycle aware" — declares `supports_fragmentation: false`
(`src/lib.rs:324`) and its `decode_message` handles only `DOT/1/`
(`:119-127`), with no fragment branch at all.

LoRa has a real gap and reports it truthfully. Twelve other adapters have the
same gap and report the opposite. **A capability flag that overstates what an
adapter does is worse than one that understates it**, because a caller can
route around a known limitation and cannot route around an unknown one.

## Acceptance Criteria

- [ ] A **discovery-based gate** in
      `crates/octo-cli/tests/security_regressions.rs`, in the shape of
      `m15_every_adapter_canonicalize_verifies_the_envelope`, that discovers
      every adapter declaring `supports_fragmentation: true` and fails unless
      that adapter implements RFC-0850 §9 — an `EnvelopeFragment`-shaped
      encode path **and** reassembly. An adapter may instead set the flag
      `false`.
- [ ] The gate is **baselined** against the twelve current offenders, so it
      fails only on NEW overclaims, and the baseline may only shrink. A stale
      entry — one whose adapter was fixed — **fails** the build, so an entry
      cannot be left behind to absorb a future finding.
- [ ] Either `octo-adapter-quic` implements reassembly for
      `FRAME_TYPE_FRAGMENT`, or it sets `supports_fragmentation: false`. It
      must not keep accepting a frame type it forwards as a complete message.
- [ ] The `// Via media upload` claim in `matrix` and `matrix-sdk` is resolved:
      either the flag is corrected to `false` and the comment removed, or the
      RFC owner rules that native upload satisfies `supports_fragmentation` —
      in which case §8.6 and §9 need amending to say so, because today they
      gate on different flags.
- [ ] `octo-adapter-lora`, whose §8.5 entry says fragmentation is mandatory,
      either implements it or its RFC-0850 §8.5 row is corrected. A table that
      says "mandatory" for an adapter that does not do it is the same defect at
      the document level.

## Must Not Happen

- **Do not satisfy this by setting every flag to `false` without reading
  RFC-0850 §8.5.** LoRa and BLE are listed there as requiring fragmentation;
  turning the flag off on those hides a real gap behind a truthful one.
- **Do not implement reassembly in `canonicalize`.** Reassembly belongs in the
  adapter's receive path, before a `RawPlatformMessage` is yielded. A
  `canonicalize` that reassembles would be parsing a message it was never
  handed.
- **Do not relax `canonicalize`'s parse** to accept a fragment frame as an
  envelope. That is how a partial message becomes a dispatched one.
- **Do not decide the matrix media-upload question in code.** It is an RFC
  ambiguity; resolve it in the RFC.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Relationship to the two neighbouring missions

This mission is about the **capability flag**, not the payload. It is
independent of `0850-adapters-drop-the-mesh-payload` (which is about the mesh
payload on send) and of `0850-irc-fragment-mode-is-not-rfc-0850-conformant`
(which is about IRC's fragment format). All three were found by the same sweep
and are filed separately because they are separately claimable.

### Verified

Every declaration line, every implementation-symbol count, QUIC's fragment
frame handling and its replay-key fallback comment, the matrix media-upload
comments, and LoRa's `false` declaration were checked against the tree before
filing.

# Mission: 0850 Thirteen Adapters Advertise Fragmentation They Do Not Implement

> **Corrected against the tree at `7ce863063` and `19b578ace`.** Five adapters
> that declared `supports_fragmentation: true` and implemented nothing now
> declare `false` — `p2p`, `qq`, `quic`, `slack` and `wechat` — so the count is
> ten, not thirteen. QUIC no longer forwards a `FRAME_TYPE_FRAGMENT` frame as a
> complete message: it consumes the length-prefixed payload to keep the stream
> aligned and then drops the frame, which satisfies the third criterion. The
> gate the first two criteria ask for landed in
> `crates/octo-cli/tests/security_regressions.rs` as
> `m0850_every_adapter_declaring_fragmentation_implements_rfc_0850_section_9`,
> with a baseline that may only shrink and that fails on a stale entry.
>
> Several claims below are now stale. They are left as written because they
> record what was measured when the mission was filed: the "honest
> counter-example" paragraph about LoRa (LoRa declares `true` and reassembles
> through a `FrameReassemblyStore`), the statement that IRC has no reassembly,
> and the claim that exactly one adapter implements anything resembling §9
> (four now do — lora, twitter, bluesky and irc).
>
> The gate's baseline holds one offender, `bluetooth`, whose only reassembly
> sits inside its test module. That is filed separately as
> `0850-bluetooth-listener-never-receives-anything.md`.
>
> Also recorded while verifying: the `supports_native_fragmentation` field this
> mission says RFC-0850 v1.12.0 adds does not exist on `CapabilityReport`, and
> neither does the `supports_upload` field it says §8.6 references.

> **Updated for RFC-0850 v2.0.0.** Five adapters now carry §9.5 fragment code
> — bluetooth, lora, twitter, bluesky, irc — so IRC is no longer the only one,
> and the sentence below saying so is historical. The overclaiming this mission
> documents is unchanged and still open: `supports_fragmentation` is `true` in
> thirteen adapters of which five fragment.

> RFC-0850 §9 defines one fragment structure and one reassembly contract. Thirteen adapters set `supports_fragmentation: true`; exactly one of them implements anything resembling it, and that one is not conformant.

## Status

Open

## Correction — what has landed since this was filed (2026-12-09)

Verified by grepping `supports_fragmentation` across `crates/` and reading the
gate at `8bd26ef43`. The banner's "ten, not thirteen" is confirmed.

**Claims that no longer hold.**

- "Thirteen adapters advertise fragmentation they do not implement." Ten adapter
  crates declare `supports_fragmentation: true` today: `lora`, `matrix-sdk`,
  `discord`, `matrix`, `twitter`, `irc`, `telegram`, `bluesky`,
  `telegram-mtproto`, `bluetooth`.
- "p2p, qq, quic, slack and wechat declare `true`." All five declare `false`
  (`crates/octo-adapter-p2p/src/lib.rs:354`, `octo-adapter-qq:259`,
  `octo-adapter-quic:980`, `octo-adapter-slack:269`, `octo-adapter-wechat:265`),
  each with a test asserting the flag's value.
- "There is no gate." The gate exists:
  `m0850_every_adapter_declaring_fragmentation_implements_rfc_0850_section_9`
  at `crates/octo-cli/tests/security_regressions.rs:5840`, over
  `FRAGMENTATION_BASELINE` (`:5678`, six entries), with the shrink-only assertion
  at `:5872` and the stale-entry assertion at `:5850`. The discovery rule is
  separately asserted by `adapter_fragmentation_declarations_reach_beyond_lib_rs`
  (`:5923`, floor of ten).

**What genuinely remains open.**

- `octo-adapter-bluetooth` is still an encode-only offender — it is a baseline
  entry, not a fix (`crates/octo-cli/tests/security_regressions.rs:5678-5694`).
- QUIC still drops a `FRAME_TYPE_FRAGMENT` frame rather than reassembling it
  (`crates/octo-adapter-quic/src/lib.rs:387-395`); it is honest only because the
  flag is now `false`.

**Not verified.** I did not run the gate, so "the baseline may only shrink and
fails on a stale entry" is verified by reading the assertions.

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

| Adapter                                     | Declares | `fragment` mentions | Implementation symbols              |
| ------------------------------------------- | -------- | ------------------- | ----------------------------------- |
| `irc`                                       | `true`   | 17                  | 5 — and not RFC-conformant          |
| `quic`                                      | `true`   | 7                   | 0 — see below                       |
| `slack`                                     | `true`   | 3                   | 0                                   |
| `matrix`, `matrix-sdk`                      | `true`   | 1–2                 | 0 — comment says "Via media upload" |
| `bluesky`, `p2p`, `qq`, `twitter`, `wechat` | `true`   | 2                   | 0                                   |
| `discord`                                   | `true`   | 1                   | 0                                   |
| `telegram`, `telegram-mtproto`              | `true`   | **0**               | 0                                   |

`telegram` and `telegram-mtproto` declare the capability and contain the word
"fragment" **nowhere else in the crate**.

### Why the flag is load-bearing, not decorative

The **implemented** mode selection reads it. `select_mode_with_max_text`
(`crates/octo-network/src/dot/transport.rs:76-106`) has five branches, and
branch 4 is:

```rust
if capabilities.supports_fragmentation {
    return Ok(TransportMode::Fragment);
}
Err(PayloadTooLargeError { .. })   // branch 5: no viable mode
```

So a caller trusting `supports_fragmentation: true` may send a payload larger
than `max_text_bytes` on an adapter with no upload path, expecting fragmentation.
On all twelve of these adapters the payload is instead dropped or the frame
refused.

**Correction, recorded because this mission originally overstated it:** RFC-0850
**§8.6's normative text does not read `supports_fragmentation` at all**. Its
fourth branch sends to `DOT/F/` unconditionally when there is no upload path, and
it has no "no viable mode" branch. The implementation disagrees and is right —
it gates on the flag and returns `PayloadTooLargeError`. §8.6 also references
`capabilities.supports_upload`, **a field that does not exist** on
`CapabilityReport`.

That is fixed by RFC-0850 **v1.12.0** (`§R-Fragmentation`), which restores the
gate and the error branch, names the field the algorithm means, and adds
`supports_native_fragmentation` so transport-native fragmentation is no longer
confused with the broad flag. **This mission's acceptance criteria are unchanged
by that amendment** — the overclaim is still an overclaim, because the broad flag
still asserts a capability twelve adapters do not have.

### The two that need careful reading

**QUIC** is not a bare overclaim, and that makes it worse rather than better.
It defines `FRAME_TYPE_FRAGMENT: u16 = 0x0002` (`src/lib.rs:52`) and accepts
that frame type on the receive path alongside `FRAME_TYPE_ENVELOPE`
(`:378`). But it then handles both **identically**: it reads the frame payload
and yields it as a standalone `RawPlatformMessage` (`:449-450`), with no
reassembly buffer anywhere. A fragment frame is treated as a complete message.

The replay key makes the consequence explicit — `DeterministicEnvelope::from_wire_bytes(&payload)`
is attempted, and on failure the code falls back to `blake3::hash(&payload)`
with the comment _"Not a full envelope (e.g. a FRAGMENT frame)"_ (`:395-402`).
So QUIC **knows** it is receiving something that is not an envelope, and
forwards it anyway. It is then `canonicalize` that rejects it.

**Matrix and matrix-sdk** declare `supports_fragmentation: true` with the
comment `// Via media upload` (`:422`, `:1202`). Media upload is §8.6's
`DOT/2/{msg_id}` native mode, which is a **different** mode from §9
fragmentation.

**This is now settled by RFC-0850 v1.12.0.** Native upload performed in chunks
**does** satisfy `supports_fragmentation`, which keeps its broad meaning: the
adapter can deliver a payload larger than `max_payload_bytes`, by any mechanism.
The matrix comment is therefore **correct as written**. What was missing was a
way to say "the transport itself fragments and reassembles", which §8.5 already
distinguishes from both upload and §9 — and that is now the separate
`supports_native_fragmentation` property.

So the matrix and matrix-sdk criterion below is **withdrawn**: their declaration
is defensible. The remaining twelve are not, because they declare the flag
while implementing none of the three mechanisms.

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
- [ ] The `// Via media upload` claim in `matrix` and `matrix-sdk` is **settled
      and needs no work**: RFC-0850 v1.12.0 confirms chunked native upload
      satisfies `supports_fragmentation`. Their declaration stands.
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
- **Do not decide the matrix media-upload question in code.** It was an RFC
  ambiguity and is now answered in RFC-0850 v1.12.0 — chunked native upload
  satisfies `supports_fragmentation`.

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

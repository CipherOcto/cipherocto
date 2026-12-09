# Mission: 0850 Implement `supports_native_fragmentation` on `CapabilityReport`

> RFC-0850 v1.12.0 specifies `supports_native_fragmentation` and states it is not implemented. Adding it touches every adapter that constructs `CapabilityReport`.

## Status

Open

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — **§R-Fragmentation**
(R-Frag-4, which specifies the property) and **§8.5 Carrier-Specific
Fragmentation** (whose table names the three mechanisms the property
distinguishes).

## Dependencies

None blocking. This mission is the implementation half of the RFC-0850 v1.12.0
amendment; the specification is already Accepted.

## Summary

RFC-0850 v1.12.0 §R-Frag-4 specifies a new capability property:

> **`supports_native_fragmentation: bool`** — the transport itself splits an
> oversized payload and reassembles it transparently, so the adapter needs no §9
> encode path and no reassembly buffer.

It is **specified and not implemented**. `CapabilityReport`
(`crates/octo-network/src/dot/adapters/mod.rs:38-73`) has no such field.

### Why a field is needed rather than a doc comment

`supports_fragmentation` keeps its broad meaning under v1.12.0: the adapter can
deliver a payload larger than `max_payload_bytes` **by any mechanism** — chunked
native upload, adapter-level §9 `EnvelopeFragment`, or a transport that
fragments natively. Those three are not interchangeable, and §8.5's table
already distinguishes them:

| Mechanism | §8.5 wording | Carriers |
| --- | --- | --- |
| Adapter-level §9 | "Multi-message with sequence markers", "Multi-line with sequence markers", "Mandatory fragmentation" | Discord, Slack, IRC, LoRa |
| Native upload | "Document attachment for large fragments", "media upload for large payloads" | Telegram, Matrix |
| Transport-native | "Stream-level framing, no fragmentation needed", "Multi-advertisement reassembly", "DataChannel fragmentation" | QUIC, BLE, WebRTC |

The operational consequence is concrete. An adapter with transport-native
fragmentation needs **no §9 code**, so a reader who takes the broad flag to mean
"this adapter fragments" would look for an encode path that correctly does not
exist — and would treat its absence as a defect. A reader who takes a narrow flag
to mean "this adapter cannot fragment" would route around a carrier that handles
it perfectly well.

### The cost is that every construction site changes

`CapabilityReport` derives `Default`, but adapters build it with **struct
literals**. Adding a field therefore breaks every construction site that does
not use `..Default::default()`. That is the real work of this mission, and it is
why the field was specified in the RFC rather than added alongside it.

### The two naming collisions must not be "fixed" here

`supports_receive_fragments` is documented as receiving **DOT/2** media
references (`mod.rs:54-60`), and `max_fragment_size` as "the largest payload the
adapter will **upload** as a single fragment" (`:66-72`). Both say "fragment"
and mean native upload.

§R-Frag-5 records them as **naming collisions** and states this RFC does not
rename a substrate field from a document. Renaming either is a separate,
breaking change with its own migration cost — **not** part of this mission.

## Acceptance Criteria

- [ ] `supports_native_fragmentation: bool` is added to `CapabilityReport`,
      defaults to `false`, and carries a doc comment naming the three mechanisms
      §8.5 distinguishes and stating that `true` means the adapter needs no §9
      path.
- [ ] Every adapter that constructs a `CapabilityReport` compiles, and each one
      sets the field **deliberately** rather than inheriting the default by
      omission.
- [ ] The three §8.5 transport-native carriers set it `true` **only if the
      transport genuinely reassembles transparently**: QUIC (stream-level
      framing), BLE (multi-advertisement reassembly), WebRTC (DataChannel
      fragmentation). An adapter that merely accepts a fragment frame type and
      forwards it as a complete message — which is what `octo-adapter-quic`
      does today at `src/lib.rs:378,449-450` — MUST set it `false`.
- [ ] **A gate** in `crates/octo-cli/tests/security_regressions.rs`, in the
      shape of `m15_every_adapter_canonicalize_verifies_the_envelope`, that
      fails on any adapter declaring `supports_native_fragmentation: true`
      while containing no reassembly path. A property nothing checks is not a
      property.
- [ ] `supports_fragmentation`'s doc comment is corrected to state its broad
      meaning, so the two flags cannot be read as synonyms.
- [ ] The `select_mode` doc comment and any mode-selection prose that names
      `supports_upload` are corrected to name `media_capabilities`.

### Why the QUIC criterion is stated as a prohibition

`octo-adapter-quic` defines `FRAME_TYPE_FRAGMENT` (`src/lib.rs:52`) and accepts
it on the receive path (`:378`), but yields the payload as a standalone
`RawPlatformMessage` (`:449-450`) with no reassembly buffer. Its replay key
falls back to `blake3::hash(&payload)` with the comment *"Not a full envelope
(e.g. a FRAGMENT frame)"* (`:395-402`).

So QUIC **recognises** a fragment and forwards it without reassembling. It must
not be the first adapter to set `supports_native_fragmentation: true`, because
that flag asserts transparent reassembly and QUIC does not perform it.

## Must Not Happen

- **Do not rename `supports_receive_fragments` or `max_fragment_size`** in this
  mission. §R-Frag-5 records them as naming collisions; renaming is a separate
  breaking change.
- **Do not use this field to weaken the payload-hash check** or
  `canonicalize`'s parse.
- **Do not set the field `true` on an adapter that implements §9
  `EnvelopeFragment` reassembly itself.** That is the opposite mechanism — the
  adapter owns both halves, so the transport is not doing the work.
- **Do not treat `supports_native_fragmentation: true` as licence to skip §9
  conformance.** It means §9 is unnecessary for that carrier, not that §9 is
  optional wherever it is needed.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Relationship to the neighbouring missions

`0850-thirteen-adapters-advertise-fragmentation-they-do-not-implement` owns the
**broad** flag's overclaim: twelve adapters declare
`supports_fragmentation: true` while implementing none of the three mechanisms.
This mission owns the **new narrow** field. They are separate because the broad
flag needs no type change while this one touches every construction site.

### Verified

`CapabilityReport`'s field list and both naming-collision doc comments, QUIC's
fragment frame handling and replay-key fallback, §8.5's table wording, and
`select_mode_with_max_text`'s five branches were all checked against the tree
before filing.

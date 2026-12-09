# Mission: 0850 `supports_native_fragmentation` Is Specified and Unbuilt

> RFC-0850 specifies `supports_native_fragmentation`, states in the same
> paragraph that it is not implemented, and says the implementation is
> mission work rather than an amendment. `CapabilityReport` still has no such
> field, so **three carriers that qualify for it — QUIC stream framing, BLE
> multi-advertisement reassembly and WebRTC DataChannel fragmentation — have
> no way to express it**, and a reader of the broad flag cannot tell an
> adapter that fragments from an adapter that rides a transport that does.
>
> **This overlaps `0850-implement-supports-native-fragmentation.md`.** That
> mission owns the same field. This one exists because the specification it
> implements has since drifted: the RFC's own field enumeration is now stale,
> and two of the three mechanisms R-Frag-4 names are quoted from a column
> RFC-0850 v2.0.0 withdrew. Read §Relationship before claiming either.

## Status

Open

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport —
**§R-Fragmentation** (R-Frag-1, R-Frag-3, R-Frag-4) and **§8.5
Carrier-Specific Fragmentation**.

## Dependencies

None blocking. The specification is Accepted; only the implementation is
missing.

## Summary

### R-Frag-4 specifies the field and says it is unbuilt

RFC-0850 §R-Frag-4 (`:1923-1946`) states the property:

> **A new property, `supports_native_fragmentation: bool`, means: the
> transport itself splits an oversized payload and reassembles it
> transparently, so the adapter needs no §9 encode path and no reassembly
> buffer.** QUIC stream framing, BLE multi-advertisement reassembly and
> WebRTC DataChannel fragmentation are the §8.5 carriers that qualify.
>
> `rfcs/accepted/networking/0850-deterministic-overlay-transport.md:1930-1934`

and closes the section with:

> `supports_native_fragmentation` is **specified here and not yet
> implemented**: `CapabilityReport` has no such field, and adding one touches
> every adapter that constructs the struct. That is mission work, not an
> amendment.
>
> `rfcs/accepted/networking/0850-deterministic-overlay-transport.md:1971-1973`

Both statements are still true at `2be618a4d`. `CapabilityReport`
(`crates/octo-network/src/dot/adapters/mod.rs:77-122`) has no such field.

### R-Frag-1 records that `supports_upload` does not exist

RFC-0850 §R-Frag-1 (`:1836-1860`):

> **`CapabilityReport` has no `supports_upload` field.** Its fields are
> `max_payload_bytes`, `supports_fragmentation`, `supports_encryption`,
> `supports_raw_binary`, `rate_limit_per_second`, `media_capabilities`,
> `supports_receive_fragments`, `supports_edited_messages` and
> `max_fragment_size`. […] The implemented `select_mode_with_max_text` gates
> native upload on `capabilities.media_capabilities.is_some()`.
>
> `rfcs/accepted/networking/0850-deterministic-overlay-transport.md:1845-1857`

Both halves verified: `supports_upload` is absent from the struct, and the
implemented selector gates on `media_capabilities.is_some()`.

### `CapabilityReport` now has **ten** fields, not nine — and the RFC's list is stale

R-Frag-1's enumeration names **nine**. The struct has **ten**:

| #   | Field                                           | `mod.rs` |
| --- | ----------------------------------------------- | -------- |
| 1   | `max_payload_bytes: usize`                      | `:85`    |
| 2   | `max_payload_unit: CeilingUnit`                 | `:89`    |
| 3   | `supports_fragmentation: bool`                  | `:91`    |
| 4   | `supports_encryption: bool`                     | `:93`    |
| 5   | `supports_raw_binary: bool`                     | `:98`    |
| 6   | `rate_limit_per_second: u32`                    | `:100`   |
| 7   | `media_capabilities: Option<MediaCapabilities>` | `:102`   |
| 8   | `supports_receive_fragments: bool`              | `:109`   |
| 9   | `supports_edited_messages: bool`                | `:114`   |
| 10  | `max_fragment_size: Option<usize>`              | `:121`   |

`max_payload_unit` was added by RFC-0850 v2.1.0
(`0850:1670`) and is not in R-Frag-1's list. So **the RFC's own
specification of the struct it is amending is out of date**, and an
implementer following R-Frag-1 to enumerate the construction sites will miss
the field that every adapter now has to set — and that three adapters
currently do not set, failing
`every_adapter_declares_the_ceiling_unit_explicitly`
(`crates/octo-cli/tests/security_regressions.rs:6013`).

### The three qualifying carriers cannot say so

R-Frag-4 names QUIC stream framing, BLE multi-advertisement reassembly and
WebRTC DataChannel fragmentation. None of the three has a field to declare
it in, and each currently declares something else:

| Carrier                  | Declares today                                                                                                                                                                                                                                                                                        | Reality                                                                                                                                                                                                                                                                                                                                  |
| ------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `octo-adapter-quic`      | `supports_fragmentation: false` (`quic :980`, comment at `:974-979`: "No fragment path exists here: this adapter neither encodes §9 frames nor reassembles them […] QUIC streams are ordered and reliable, so the receive path drops `FRAME_TYPE_FRAGMENT` rather than forwarding a partial message") | It accepts `FRAME_TYPE_FRAGMENT` at `quic :377-378`, reads the payload to keep the length-prefixed stream aligned, and then **drops** the frame (`:387-399`) — no reassembly buffer. It therefore must not set the new field `true`, and it is the carrier whose declaration is closest to R-Frag-4's meaning while unable to express it |
| `octo-adapter-bluetooth` | `supports_fragmentation: true` (`bluetooth :304`)                                                                                                                                                                                                                                                     | It **does** implement §9 framing itself (`bluetooth :224-228`), so under R-Frag-4's meaning it is the **opposite** mechanism and must set the new field `false`                                                                                                                                                                          |
| `octo-adapter-webrtc`    | `supports_fragmentation: false` (`webrtc :229`)                                                                                                                                                                                                                                                       | R-Frag-4 names DataChannel fragmentation as qualifying, but the adapter's declaration says nothing about whether the transport reassembles transparently                                                                                                                                                                                 |

So the field's absence is not cosmetic: the two carriers whose declarations
are closest to the truth (`quic`, `webrtc`) are the two that cannot express
it, and the one that must be _excluded_ from it (`bluetooth`) is the one that
currently declares the broad flag.

### The evidence R-Frag-3 and R-Frag-4 cite has been withdrawn

R-Frag-3's three-mechanism table (`:1899-1904`) is built from §8.5's wording:
"Multi-message with sequence markers", "Multi-line with sequence markers",
"Mandatory fragmentation", "Document attachment for large fragments",
"Stream-level framing, no fragmentation needed", "Multi-advertisement
reassembly", "DataChannel fragmentation". R-Frag-4 repeats three of those
phrases as the qualifying carriers (`:1932-1934`).

**RFC-0850 v2.0.0 withdrew that column:**

> **The former per-carrier "Fragment Strategy" column is withdrawn.** It
> described five mechanisms — sequence markers, multi-advertisement
> reassembly, document attachment, DataChannel fragmentation, duty-cycle
> awareness — of which the tree implemented one, and it implied each carrier
> had a bespoke strategy to discover.
>
> `rfcs/accepted/networking/0850-deterministic-overlay-transport.md:807`
> (version-history row `:1668`)

The distinction R-Frag-3 draws survives — the three mechanisms are real and
different — but its **citations do not**. §8.5's replacement table
(`:798-803`) names only Bluetooth, LoRa, Twitter and Bluesky, and it
describes them as frame budgets, not strategies. An implementer following
R-Frag-4's "the §8.5 carriers that qualify" will look for a column that is no
longer there.

The withdrawal has already leaked into the code: `bluetooth :298-303` and
`lora :399-404` both justify `supports_fragmentation: true` by quoting the
withdrawn column.

## Acceptance Criteria

- [ ] `supports_native_fragmentation: bool` exists on `CapabilityReport`,
      defaults to `false`, and carries a doc comment stating **R-Frag-4's
      meaning** — the transport splits and reassembles transparently, so the
      adapter needs no §9 encode path and no reassembly buffer
      (`0850:1930-1932`) — and naming the three mechanisms R-Frag-3
      distinguishes.
- [ ] The **three qualifying carriers declare it deliberately**: QUIC, BLE
      and WebRTC each set the field explicitly rather than inheriting the
      default, and each declaration is defensible against R-Frag-4's
      condition ("the transport reassembles transparently and the adapter
      therefore requires no §9 path", `0850:1944-1946`).
- [ ] `octo-adapter-quic` sets it **`false`**. It accepts `FRAME_TYPE_FRAGMENT`
      and drops the frame after consuming its payload to keep the stream
      aligned (`quic :377-399`) — it has no reassembly buffer, so it does not
      meet R-Frag-4's condition. `octo-adapter-bluetooth` sets it **`false`**,
      because it implements §9 framing itself (`bluetooth :224-228`) — the
      opposite mechanism.
- [ ] **Nothing reads `supports_native_fragmentation` as a substitute for
      `supports_fragmentation`.** The two keep R-Frag-4's stated meanings:
      the broad flag means "this adapter can deliver a payload larger than
      `max_payload_bytes`, by any mechanism" (`0850:1925-1928`), and the
      narrow flag means the transport does it.
- [ ] R-Frag-1's field enumeration is **corrected to ten fields**, including
      `max_payload_unit`, so an implementer enumerating construction sites
      from the RFC sees the same struct the tree has.
- [ ] R-Frag-3's and R-Frag-4's citations to §8.5's withdrawn Fragment
      Strategy column are **repaired** — either by restating the three
      mechanisms without quoting a column that no longer exists, or by
      re-deriving the qualifying-carrier list from §8.5's current table.
- [ ] A **gate** in `crates/octo-cli/tests/security_regressions.rs`, in the
      shape of `m15_every_adapter_canonicalize_verifies_the_envelope`, fails
      on any adapter declaring `supports_native_fragmentation: true` while
      containing no reassembly path, and fails on any adapter that does not
      set the field inside `capabilities()`.
- [ ] The stale citations in `bluetooth :298-303` and `lora :399-404` to
      §8.5's strategy column are corrected, in the same change.

## Must Not Happen

- **Do not fold this into `supports_fragmentation`.** R-Frag-4 states the two
  MUST NOT be conflated and gives the operational reason: an adapter with
  both set needs no §9 code, "so a reader who takes the broad flag to mean
  'this adapter fragments' would look for an encode path that correctly does
  not exist — and, worse, would treat its absence as a defect"
  (`0850:1936-1942`).
- **Do not add the field without the RFC's stated meaning.** A `bool` named
  `supports_native_fragmentation` whose doc comment does not say
  "reassembles transparently, so the adapter needs no §9 path" is a fourth
  mechanism wearing the third mechanism's name.
- **Do not set it `true` on an adapter that implements §9
  `EnvelopeFragment` reassembly itself.** That is the opposite mechanism —
  the adapter owns both halves, so the transport is not doing the work.
- **Do not treat `supports_native_fragmentation: true` as licence to skip §9
  conformance.** It means §9 is unnecessary for that carrier, not that §9 is
  optional wherever it is needed.
- **Do not rename `supports_receive_fragments` or `max_fragment_size`.**
  R-Frag-5 records them as naming collisions and states this RFC does not
  rename a substrate field from a document (`0850:1959-1962`).

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Relationship to `0850-implement-supports-native-fragmentation`

That mission is open and owns the same field, with the same acceptance
criteria in substance: add the field, set it deliberately everywhere, keep
QUIC `false`, gate it. **Claim one, not both** — they are not separately
reviewable, and the second claim would duplicate the diff.

This mission adds three things that mission does not carry, all of which
arose from RFC-0850 changing after it was filed:

1. R-Frag-1's field enumeration is **stale** — the struct has ten fields and
   the RFC names nine.
2. R-Frag-3's and R-Frag-4's **evidence is withdrawn** — they quote §8.5's
   Fragment Strategy column, which v2.0.0 removed.
3. `bluetooth` and `lora` carry **code comments citing that withdrawn
   column**, so the withdrawal's blast radius reached the tree and stopped
   there.

If the two are merged, the merged mission should keep those three criteria.

### Relationship to `0850-thirteen-adapters-advertise-fragmentation-they-do-not-implement`

That mission owns the **broad** flag's overclaim and needs no type change.
This one owns the **narrow** field and touches every construction site.

### Verified

Read against the tree at `2be618a4d` on `next`: R-Frag-1's quoted field list
and selector claim; R-Frag-3's mechanism table; R-Frag-4's property
definition, qualifying-carrier sentence and "specified here and not yet
implemented" paragraph; §8.5's withdrawal paragraph and its version-history
row; `CapabilityReport`'s ten fields with line numbers; QUIC's
`supports_fragmentation` declaration, its comment and its fragment-frame
drop path; Bluetooth's and LoRa's declarations and their stale §8.5
citations; WebRTC's declaration; and the
`every_adapter_declares_the_ceiling_unit_explicitly` gate, run directly.

**Not verified:** whether QUIC stream framing, BLE multi-advertisement
reassembly and WebRTC DataChannel fragmentation in fact reassemble
transparently at the transport layer. R-Frag-4 asserts they qualify; this
mission records that assertion and the requirement that each declaration be
defensible, without re-deriving the transports' behaviour.

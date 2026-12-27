# Mission: 0850 `supports_native_fragmentation` Is Specified and Unbuilt

> RFC-0850 specifies `supports_native_fragmentation`, states in the same
> paragraph that it is not implemented, and says the implementation is
> mission work rather than an amendment. `CapabilityReport` still has no such
> field, so **three carriers that qualify for it — QUIC stream framing, BLE
> multi-advertisement reassembly and WebRTC DataChannel fragmentation — have
> no way to express it**, and a reader of the broad flag cannot tell an
> adapter that fragments from an adapter that rides a transport that does.
>
> **This mission absorbed `0850-implement-supports-native-fragmentation.md` on
> 2026-12-09, and that file was deleted.** The older mission owned the same
> field. Its surviving content is folded in below, and what was dropped as stale
> is recorded in §Merged record rather than silently lost.

## Status

**Closed 2026-12-27 — all ten acceptance criteria are met.** The field landed in RFC-0850 v2.2.0; the twenty-five adapter declarations and the gate are in the tree. Archived to `missions/archived/completed/`.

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

- [x] `supports_native_fragmentation: bool` exists on `CapabilityReport`,
      defaults to `false`, and carries a doc comment stating **R-Frag-4's
      meaning** — the transport splits and reassembles transparently, so the
      adapter needs no §9 encode path and no reassembly buffer
      (`0850:1930-1932`) — and naming the three mechanisms R-Frag-3
      distinguishes.
- [x] The **three qualifying carriers declare it deliberately**: QUIC, BLE
      and WebRTC each set the field explicitly rather than inheriting the
      default, and each declaration is defensible against R-Frag-4's
      condition ("the transport reassembles transparently and the adapter
      therefore requires no §9 path", `0850:1944-1946`).
- [x] `octo-adapter-quic` sets it **`false`**. It accepts `FRAME_TYPE_FRAGMENT`
      and drops the frame after consuming its payload to keep the stream
      aligned (`quic :377-399`) — it has no reassembly buffer, so it does not
      meet R-Frag-4's condition. `octo-adapter-bluetooth` sets it **`false`**,
      because it implements §9 framing itself (`bluetooth :224-228`) — the
      opposite mechanism.
- [x] **Nothing reads `supports_native_fragmentation` as a substitute for
      `supports_fragmentation`.** The two keep R-Frag-4's stated meanings:
      the broad flag means "this adapter can deliver a payload larger than
      `max_payload_bytes`, by any mechanism" (`0850:1925-1928`), and the
      narrow flag means the transport does it.
- [x] R-Frag-1's field enumeration is **corrected to eleven fields**, including
      `max_payload_unit` and `supports_native_fragmentation`, so an implementer
      enumerating construction sites from the RFC sees the same struct the tree has.
- [x] R-Frag-3's and R-Frag-4's citations to §8.5's withdrawn Fragment
      Strategy column are **repaired** — either by restating the three
      mechanisms without quoting a column that no longer exists, or by
      re-deriving the qualifying-carrier list from §8.5's current table.
- [x] A **gate** in `crates/octo-cli/tests/security_regressions.rs`, in the
      shape of `m15_every_adapter_canonicalize_verifies_the_envelope`, fails
      on any adapter declaring `supports_native_fragmentation: true` while
      containing no reassembly path, and fails on any adapter that does not
      set the field inside `capabilities()`.
- [x] The stale citations in `bluetooth :298-303` and `lora :399-404` to
      §8.5's strategy column are corrected, in the same change.
- [x] `supports_fragmentation`'s **own doc comment** states its broad meaning —
      the adapter can deliver a payload larger than `max_payload_bytes` **by any
      mechanism** — so the two flags cannot be read as synonyms by a reader who
      never opens the RFC.
- [x] The `select_mode` doc comment, and any mode-selection prose that still
      names `supports_upload`, is corrected to name `media_capabilities`.
      R-Frag-1 records that `supports_upload` does not exist, so prose naming it
      is describing a field the substrate does not have.

### What landed, and the one number that changed

All ten criteria above are met. The field is on `CapabilityReport`, all
twenty-five adapter surfaces declare it explicitly inside `capabilities()`, and
**every declaration is `false` — measured, not defaulted.** None of R-Frag-4's
three named mechanisms is performed by a transport in this tree: QUIC frames its
own stream and drops a fragment frame after consuming its payload; Bluetooth
emits §9 fragments itself and holds its reassembly store inside `#[cfg(test)]`;
WebRTC has no data channel wired at all. The gate
`every_adapter_declares_native_fragmentation_and_earns_a_true` was verified to
fail in **both** directions — an unearned `true` on Bluetooth, and a deleted
declaration on QUIC.

**The field count was corrected during closeout.** R-Frag-1's enumeration in
RFC-0850 v2.2.0 names **eleven** fields: `max_payload_unit` and the field this
mission adds sit alongside the original nine.

**Verified after the fact:** `octo-adapter-telegram` is excluded from the root
workspace, so `-p` cannot resolve it, but a standalone
`cargo check --manifest-path crates/octo-adapter-telegram/Cargo.toml --all-targets`
is clean. Its change is one field in a spread literal that uses
`..Default::default()`.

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

(unclaimed; closed directly 2026-12-27 after all criteria landed)

## Pull Request

(none — closed directly after all criteria landed)

## Notes

### Merged record — `0850-implement-supports-native-fragmentation.md`

That mission was open, unclaimed, and owned the same field. It was **deleted on
2026-12-09** and its content folded here, because two missions claiming one
field are not separately reviewable and a second claim would duplicate the diff.
Only the survivor referenced it, so no cross-reference was broken.

**Carried over, because it is still true and this mission did not carry it:**

1. **Every construction site changes.** `CapabilityReport` derives `Default`,
   but adapters build it with **struct literals**. Adding a field therefore
   breaks every construction site that does not use `..Default::default()`, and
   that is the real work of this mission — it is why the RFC specified the field
   rather than adding it alongside.
2. **The broad flag's doc comment must state its broad meaning**, and the
   mode-selection prose that names the non-existent `supports_upload` must name
   `media_capabilities`. Both are now acceptance criteria above.
3. **The naming collisions must not be "fixed" here.** `supports_receive_fragments`
   is documented as receiving DOT/2 media references and `max_fragment_size` as
   the largest payload the adapter will upload as a single fragment; both say
   "fragment" and mean native upload. §R-Frag-5 records them as naming
   collisions and states this RFC does not rename a substrate field from a
   document. That prohibition is in §Must Not Happen above.

**Dropped, because it was stale at HEAD:**

1. **"RFC-0850 v1.12.0 specifies the field."** The RFC is v2.1.0, and v2.1.0 is
   what added `max_payload_unit` — the field R-Frag-1's enumeration omits.
2. **"`CapabilityReport` (`mod.rs:38-73`) has no such field."** The struct now
   spans `mod.rs:77-122` and has ten fields; the line range and the count were
   both stale.
3. **"QUIC … yields the payload as a standalone `RawPlatformMessage`."** That
   was true before commit `19b578ace`; QUIC now consumes the length-prefixed
   payload to keep the stream aligned and **drops** the frame. This mission's
   QUIC criterion states the current behaviour.
4. **"Twelve adapters declare `supports_fragmentation: true` while implementing
   none of the three mechanisms."** Five adapters were corrected to `false` in
   commit `7ce863063`, and the broad flag's overclaim is now gated by
   `m0850_every_adapter_declaring_fragmentation_implements_rfc_0850_section_9`
   with a baseline holding one offender (`bluetooth`). The broad flag is owned by
   `0850-thirteen-adapters-advertise-fragmentation-they-do-not-implement`, not
   by this mission.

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

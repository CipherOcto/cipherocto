# Mission: 0850 LoRa's Ceiling Depends on the Data Rate

> **RFC-0850 v2.1.0 already corrected LoRa's ceiling from 256 to 242 and said
> the rest is open work:** "**No constant is safe at every data rate** — the
> application payload falls to 51 bytes in EU868 at SF10-SF12 and to 11 bytes
> at US915 DR0 — so 242 is an upper bound rather than a guarantee, and
> **reading the modem's configured data rate remains open work**"
> (`rfcs/accepted/networking/0850-deterministic-overlay-transport.md:1670`).
> The adapter's own constant carries the same paragraph and ends "That is
> tracked as a mission rather than papered over here"
> (`crates/octo-adapter-lora/src/lib.rs:69-74`). This is that mission.

## Status

Open

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — **§3.1** (the
platform table's LoRa row) and **§8.5 Carrier-Specific Fragmentation** (the
frame budget). RFC-0858 §2.7.7 consumes the same number.

## Dependencies

None blocking. Independent of
`0850-the-max-payload-column-does-not-say-what-it-measures`, which owns what
the column measures; this mission owns a value that is **not a value** — it
is a function of the deployment.

## Summary

### The constant and where it goes

`octo-adapter-lora` declares:

```rust
/// The largest LoRa application payload this adapter frames for.
const MAX_PAYLOAD_BYTES: usize = 242;
```

`crates/octo-adapter-lora/src/lib.rs:75`. It is surfaced through
`LoraAdapter::max_payload_bytes()` (`:167-169`) and passed straight to the
§9.5 framing entry point as the frame budget:

```rust
let frames = fragment_frame::frame_envelope(
    &wire_bytes,
    envelope.envelope_id,
    Self::max_payload_bytes(),
)
```

`crates/octo-adapter-lora/src/lib.rs:293-297`.

### Why no constant is safe

A LoRa frame's length field is 8 bits, so the physical layer tops out at 255
bytes; the LoRaWAN MAC adds 8, giving 242 as the application payload at the
fastest data rates. It falls from there:

| Configuration      | Application payload |
| ------------------ | ------------------- |
| Fastest data rates | 242 bytes           |
| EU868, SF10–SF12   | 51 bytes            |
| US915, DR0         | 11 bytes            |

Those figures are stated in the adapter's own constant doc
(`lora :69-71`) and in RFC-0850's v2.1.0 row
(`0850:1670`) — **not independently verified against a LoRaWAN regional
parameters document in this mission**, and recorded here as the tree's
stated figures.

The consequence is arithmetic, not subtle. At 242 the adapter frames a
282-byte envelope into **2** frames (RFC-0850 §8.5's table says 2,
`:801`). At EU868 SF12's 51 bytes it needs **6**; at US915 DR0's 11 bytes it
needs **26**. The adapter emits 2 and writes them to a serial port. **An
adapter deployed at a slow data rate frames messages its radio cannot
carry.**

### The budget is also in the wrong unit for what it bounds

`frame_envelope`'s third parameter is `frame_budget: usize`, and the
substrate documents it as "**encoded frame characters**, which is the unit
every constrained carrier's ceiling is stated in — bytes for a byte-ceiling
carrier, characters for a character-ceiling carrier, and the two coincide
because base64 is ASCII"
(`crates/octo-network/src/dot/fragment_frame.rs:177-180`).

So the 242 the adapter passes is a **frame budget in encoded characters**, and
the bytes that survive it are
`3 * floor((242 - 6) / 4) - 20 = 3 * 59 - 20 = 157`
(`fragment_frame.rs:191-199`, with `FRAGMENT_FRAME_PREFIX` and the 20-byte
`FRAGMENT_WIRE_HEADER_BYTES` from RFC-0850 v2.0.0). 242 is the radio's
application-payload **byte** ceiling; the adapter uses it as an encoded
**character** budget. It happens to be conservative — a 242-character frame
carries fewer bytes than a 242-byte payload — but the two are different
quantities and only one of them is what the radio's length field bounds.

### The terminator is not subtracted, and §8.5 says it must be

RFC-0850 §8.5 states the budget rule: "The budget is what the carrier accepts
for one frame, **after the carrier's own per-item overhead is subtracted** —
IRC's `PRIVMSG <channel> :` prefix and CRLF, **a serial line terminator**, a
post's surrounding JSON. An adapter that ignores its own overhead will
produce frames its carrier rejects" (`0850:794`).

The adapter writes each frame as a newline-terminated line:

```rust
for frame in &frames {
    let line = format!("{frame}\n");
    file.write_all(line.as_bytes()).await
```

`crates/octo-adapter-lora/src/lib.rs:311-314`. The `\n` is outside the 242
budget, so a maximal frame occupies **243** bytes on the wire — one over the
ceiling the constant names. The serial listener's own bound is far larger
(`MAX_LINE_BYTES = 4096`, `lora :87`), so nothing in the adapter catches it.

### Raw LoRa or LoRaWAN is never stated

The adapter's module doc says only "LoRa radio adapter using serial port
bridge. Envelopes are base64-encoded and written to the serial port;
incoming data is read and decoded" (`lora :3-4`). Its config carries
`serial_port` and `baud_rate` (`lora :46-48`) and nothing else — no region,
no data rate, no spreading factor, no MAC. **A search of the crate finds no
occurrence of `LoRaWAN`, `data rate`, `SF10`, `DR0` or `spreading factor`
outside the constant's own doc comment**, and no occurrence of `LoRaWAN`
anywhere in the repository.

That matters because the 242 figure is a **LoRaWAN** number: it is the
physical layer's 255 minus the MAC's 8. A raw LoRa deployment has no MAC and
a different ceiling; a LoRaWAN deployment's ceiling is region- and
rate-dependent. **The adapter does not say which it is, and its ceiling is
only defensible under one of the two.**

### The fix is to read the modem, not to pick a smaller constant

No constant is correct. The adapter has to read the modem's configured data
rate — or the region plus the data rate — and derive the frame budget from
it. The serial bridge already has a channel to the modem: it opens the port
(`lora :198`, `:302`) and reads lines (`:189-260`). Nothing today queries the
modem's configuration, and nothing in the adapter's config carries it.

### RFC-0858 carries the stale number

RFC-0858 §2.7.7 excludes LoRa from onion routes at "**LoRa** (256)"
(`rfcs/accepted/networking/0858-onion-relay-routing.md:1765`) and attributes
that figure to "**RFC-0850 §8.5** ('Carrier-Specific Fragmentation')"
(`:1742-1743`) — a table RFC-0850 v2.0.0 withdrew (`0850:807`). RFC-0850's
§3.1 now says 242 (`:206`). The exclusion survives either way (both are far
below §2.7.7's 1686-byte threshold), but the two RFCs state different
numbers for one carrier.

## Acceptance Criteria

- [ ] The adapter derives its frame budget from the **modem's configured
      data rate** (or region + data rate), not from a constant. The constant
      may remain as the upper bound and as the default when the modem cannot
      be queried, and the code must say which it is using.
- [ ] The adapter **states whether it is raw LoRa or LoRaWAN**, in its module
      doc and in its config. The 242 figure is a LoRaWAN application-payload
      ceiling; a raw-LoRa deployment must not inherit it silently.
- [ ] The **serial line terminator is subtracted from the frame budget**,
      per RFC-0850 §8.5's stated rule (`0850:794`), so a maximal frame does
      not occupy 243 bytes on the wire.
- [ ] The adapter's declared `max_payload_bytes` and the `frame_budget` it
      passes to `frame_envelope` are **reconciled as the different
      quantities they are** — an application-payload byte ceiling and an
      encoded-frame character budget. Today one number serves both
      (`lora :75`, `:293-297`).
- [ ] A **test** asserts that at a data rate whose application payload is
      below 242 the adapter produces frames the radio can carry, rather than
      frames sized for the fastest rate. A constant that is right at one rate
      and wrong at the others is not testable by asserting its value.
- [ ] The adapter sets `max_payload_unit` explicitly. It currently relies on
      `..Default::default()` (`lora :411`) and is one of the three adapters
      failing `every_adapter_declares_the_ceiling_unit_explicitly`
      (`crates/octo-cli/tests/security_regressions.rs:6013`).
- [ ] RFC-0858 §2.7.7's LoRa figure is corrected from 256 to whatever
      RFC-0850 states, in the same change, and its citation to §8.5's
      withdrawn ceiling table is repaired.

## Must Not Happen

- **Do not lower the constant to the worst case.** 11 bytes at US915 DR0
  would make a 282-byte envelope 26 frames on every deployment, including
  the fast ones that carry 242. The ceiling is a function of the deployment,
  not a single safe number.
- **Do not treat 242 as a guarantee.** It is the best case at the fastest
  data rates, and both RFC-0850 (`0850:1670`) and the adapter
  (`lora :69-74`) say so.
- **Do not hard-code a region.** EU868 and US915 are not the only regions,
  and a region without a data rate still does not determine a ceiling.
- **Do not subtract the MAC's 8 bytes twice**, or model the physical layer's
  255 as the application payload.
- **Do not paper over the raw-LoRa/LoRaWAN question by asserting the
  deployment.** The adapter is the only place that can state it, and the
  ceiling's derivation depends on the answer.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### What v2.1.0 already closed, so this mission does not re-file it

The old value of **256** exceeded even the physical layer's 8-bit maximum of
255, so it could only ever have produced frames the radio cannot send. That
is corrected: RFC-0850 §3.1 reads 242 (`0850:206`), §8.5's frame-budget
table reads 242 chars (`:801`), and the adapter's constant reads 242
(`lora :75`). **This mission is not about 256.** It is about the fact that
242 is an upper bound at one data rate and a fiction at the others, and that
the adapter has no way to know which it is deployed at.

### The adapter's fragment comment cites a withdrawn column

`lora :399-404` justifies `supports_fragmentation: true` with "RFC-0850 §8.5
lists LoRa as 'Mandatory fragmentation, duty-cycle aware'". RFC-0850 v2.0.0
withdrew that column: "**The former per-carrier 'Fragment Strategy' column is
withdrawn**" (`0850:807`). The declaration is defensible — the adapter does
frame through §9.5 — but the citation is to a column that no longer exists.

### Verified

Read against the tree at `2be618a4d` on `next`: `MAX_PAYLOAD_BYTES` and its
doc comment; the `frame_envelope` call site; the newline-terminated write
loop; `MAX_LINE_BYTES`; the config struct's two fields; the module doc; the
absence of any `LoRaWAN`/data-rate/region symbol in the crate and of
`LoRaWAN` anywhere in the repository; `max_payload_for_frame_budget`'s
arithmetic and its unit doc; RFC-0850 §3.1's LoRa row, §8.5's frame-budget
table and budget rule, and the v2.1.0 version-history row; and RFC-0858
§2.7.7's LoRa figure.

**Not verified:** the 242 / 51 / 11 figures against a LoRaWAN regional
parameters specification. They are stated by RFC-0850 v2.1.0 and by the
adapter's own doc comment, and are reproduced here as the tree's figures
rather than as independently confirmed ones.

### One acceptance criterion is already met (2026-12-09)

The criterion requiring the adapter to set `max_payload_unit` explicitly is
**stale**. It is declared at `crates/octo-adapter-lora/src/lib.rs:401` as
`octo_network::dot::adapters::CeilingUnit::Bytes`, and
`every_adapter_declares_the_ceiling_unit_explicitly`
(`crates/octo-cli/tests/security_regressions.rs:6013`) passes — the mission's
claim that LoRa is one of three adapters failing it no longer holds.

The `..Default::default()` this criterion cites is still present at `:421`,
but it now fills fields other than the ceiling unit.

The remaining criteria are untouched by this note: deriving the frame budget
from the modem's configured data rate, stating raw-LoRa versus LoRaWAN,
subtracting the serial line terminator, reconciling the payload ceiling with
the encoded-frame budget, the rate-dependent test, and the RFC-0858 §2.7.7
correction. The mission's status is unchanged.

### The send-path test has landed (2026-12-09)

`send_message_writes_fragments_that_reassemble_to_the_envelope` now covers
the serial write. `send_message` opens the port with `write(true)` and no
`create`, so a regular file stands in for the device and must already exist,
which is what a real serial device does.

The test asserts the bytes that actually reached the port reassemble to the
envelope, rather than only that `send_message` returned `Ok`, and it goes
through the same `reassemble_batch` the receive path uses. It was checked in
the failing direction by making the send path write only the first frame: the
test reports one line where framing produced two.

This closes the `send_message` criterion in the sibling mission
`0850-four-adapters-cannot-transmit-any-envelope`, which said an adapter
whose send path has no test cannot be said to work. That mission's remaining
criterion — Twitter and Bluesky polling their timelines — is untouched.

The other criteria on this mission are untouched: deriving the frame budget
from the modem's data rate, raw-LoRa versus LoRaWAN, the serial line
terminator, reconciling the payload ceiling with the frame budget, the
rate-dependent test, and the RFC-0858 §2.7.7 correction.

# Mission: 0850 Adapter Carrier Ceilings Disagree With RFC-0850 §8.5

> **Corrected against the tree at `5c513b94a` and RFC-0850 v2.1.0.** Three of this
> mission's findings are now resolved and its decisive one is stale:
>
> - **Bluetooth's ceiling is 244, not 512.** The adapter declares 244 and matches
>   the ratified ruling, so the first acceptance criterion is satisfied in code.
>   The doc comment above the constant still narrated the old 512 state and the
>   module doc still read "512 bytes (BLE mesh typical MTU)"; both are corrected.
> - **LoRa's ceiling is 242, not 256.** A LoRa frame's length field is 8 bits, so
>   the physical layer tops out at 255 bytes and the application payload at 242 at
>   the best data rates. 256 exceeded even the physical layer's maximum. The row
>   in this mission's table reading "LoRa | 256 | 256 | agrees" is therefore
>   wrong: both sides were wrong together. The residual — that no constant is safe
>   at every data rate — is now
>   `0850-lora-ceiling-depends-on-the-data-rate.md`.
> - **WebRTC is resolved by RFC decision, as this mission required.** A data
>   channel's ceiling is negotiated through `a=max-message-size` (RFC 8841) and
>   **65536 is assumed when a peer omits the attribute**, so 65536 is the interop
>   floor rather than a fixed ceiling. The adapter declared 262,144 — a
>   best-case-browser figure — and now declares 65536, with the negotiated
>   `RTCSctpTransport.maxMessageSize` superseding it once a data channel is wired.
>
> Still open and unchanged: the column's meaning (what the number bounds), the
> impossible Bluesky and Twitter byte estimates, RFC-0858 §2.7.7's exclusion list
> built on them, the twelve adapters with no normative row, and the seven adapters
> returning a character count from a field named bytes. `CapabilityReport` gains a
> `max_payload_unit` field in the same change, which declares the unit but does
> **not** answer what the number bounds — that remains this mission's subject.

> **Updated for RFC-0850 v2.0.0.** §8.5's per-carrier "Fragment Strategy"
> column is withdrawn, and its "Max Payload" column is replaced by a stated
> frame budget in characters for the four carriers that fragment. The
> divergence this mission documents is unchanged in substance and remains open:
> this RFC cannot verify a platform's published limit, so the adapters'
> declared ceilings are recorded as declarations rather than as truth.

> RFC-0850 v1.7.2 ratified BLE's ceiling at 244 bytes and corrected both of its own tables and the architecture document. The adapter still declares 512 — the exact value that correction removed.

## Status

Open

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — **§8.5 Carrier-Specific
Fragmentation** (the Max Payload column) and the **Supported Platform Types**
table, plus the **v1.7.2** amendment that ruled BLE's ceiling.

## Dependencies

None blocking.

## Summary

### The decisive one: Bluetooth still declares the value v1.7.2 corrected away

RFC-0850 **v1.7.2** (2026-11-25) is explicit:

> The table said **512 bytes**, while §8.5's Carrier-Specific Fragmentation table
> has said **244 bytes** for BLE since the table was written … **244 bytes is
> correct**: it is BLE's usable payload per advertisement, and §8.5's
> fragmentation strategy for BLE is "Multi-advertisement reassembly", which is
> only coherent if a single advertisement carries at most 244 bytes. … The same
> value was copied into `docs/architecture/octo-network-architecture.md` §15.1
> and is corrected there too.

v1.7.3 **ratified** it. Both of the RFC's tables now read 244
(`:205`, `:801`), and the architecture document was corrected.

**`octo-adapter-bluetooth` still declares 512:**

```rust
/// BLE mesh typical max payload.
const MAX_PAYLOAD_BYTES: usize = 512;
```

`crates/octo-adapter-bluetooth/src/lib.rs:51`.

So a ratified correction reached the RFC's platform table, the RFC's §8.5
table, and the architecture document — and **not the adapter**. An adapter
declaring a ceiling 2.1× the ratified one will refuse payloads the RFC says BLE
carries, and will accept fragments that cannot fit in an advertisement.

### The rest of the sweep

Every adapter's declared `max_payload_bytes` against §8.5's Max Payload column:

| Carrier | §8.5 | Adapter declares | Verdict |
| --- | --- | --- | --- |
| Bluetooth | 244 | **512** | **contradicts a ratified ruling** |
| WebRTC | 65536 | **262_144** | **4× — no ruling exists** |
| Webhook | Unlimited | **1_048_576** | RFC says unlimited, adapter caps |
| QUIC | Unlimited | **1_048_576** | RFC says unlimited, adapter caps |
| IRC | 512 | **480** | column-semantics ambiguity, see below |
| Telegram | 4096 | 4096 | agrees |
| Discord | 2000 | 2000 | agrees |
| Matrix | 65536 | 65536 | agrees |
| Slack | 40000 | 40_000 | agrees |
| Signal | 65536 | 65_536 | agrees |
| Nostr | 65536 | 65_536 | agrees |
| WhatsApp | 65536 | 65_536 | agrees |
| LoRa | 256 | 256 | agrees |

**IRC is not a code defect but a table-semantics defect.** The adapter computes
`MAX_PAYLOAD_PER_MSG = IRC_MAX_LINE_BYTES - PRIVMSG_OVERHEAD_TYPICAL` =
`512 - 32` = **480** (`src/lib.rs:208,225-227`). That is correct engineering:
512 is the IRC *line* limit, and the payload must fit after `PRIVMSG` overhead.
But §8.5's column is headed **Max Payload** and says 512 for IRC — so the same
column means "payload ceiling" for Telegram and Discord and "line limit" for
IRC. **A reader sizing a payload from §8.5 alone would overshoot IRC by 32
bytes.**

### Seven adapters return character counts from a field named `max_payload_bytes`

This is the sharper half of the finding, and it is a **unit conflation in a
substrate field**, not a wrong number.

`CapabilityReport.max_payload_bytes` is a `usize` named **bytes**. For seven
adapters it holds the RFC's **character** count instead:

| Adapter | Declares | RFC platform-table wording |
| --- | --- | --- |
| `bluesky` | `300` | 300 **graphemes** (~221B) |
| `twitter` | `280` | 280 **chars** (~206B) |
| `reddit` | `10_000` | 10000 **chars** |
| `wechat` | `2048` | 2048 **chars** |
| `dingtalk` | `20_000` | 20000 **chars** |
| `lark` | `30_000` | 30000 **chars** |
| `qq` | `2000` | 2000 **chars** |

The other eighteen declare byte counts. So **one field means two different
things depending on which adapter filled it in**, and nothing in the type says
which.

The consequence is concrete. `select_mode_with_max_text` reports
`PayloadTooLargeError { payload_len, max_payload: capabilities.max_payload_bytes }`
— so a Twitter refusal says "max 280" when the byte ceiling is not 280 and the
character ceiling is. Any caller comparing a byte-length payload against
`max_payload_bytes` is comparing bytes to characters: a 280-byte ASCII payload
is 280 chars and sits exactly at Twitter's limit, while a 280-byte UTF-8 payload
may be ~93 characters and fit with room to spare. **The comparison is wrong in
both directions.**

### The RFC's own byte estimates are below the UTF-8 minimum

The platform table gives Bluesky "300 graphemes (~221B)" and Twitter
"280 chars (~206B)". **A UTF-8 string cannot have fewer bytes than
characters** — every character is at least one byte — so 300 graphemes require at
least 300 bytes and 280 chars require at least 280 bytes. Both parenthetical
estimates are impossible.

They are most likely **measured averages** of real posts rather than ceilings,
which would explain the values and would also mean the column is mislabelled: it
is headed **Max Payload**, and an average is not a maximum. RFC-0858 §2.7.7
cites the same figures, so the error propagates.

### Twelve adapters have no §8.5 row at all

§8.5 lists thirteen carriers. Twelve more adapters declare a ceiling with no
normative row behind it:

`bluesky` 300, `dingtalk` 20_000, `lark` 30_000, `p2p` 65_536, `qq` 2000,
`reddit` 10_000, `twitter` 280, `wechat` 2048, `matrix-sdk` 65_536,
`telegram-mtproto` (via `envelope::TELEGRAM_TEXT_BYTES`), `tcp`
(`MAX_FRAME_SIZE`), `udp` (`MAX_DATAGRAM_SIZE`).

For these the RFC specifies nothing, so "is this ceiling right?" has no
normative answer to check against.

### A second defect in the same table, already filed

§8.5's **Fragment Strategy** column describes behaviour no adapter implements:
Discord and Slack say "Multi-message with sequence markers" while containing no
fragment implementation, IRC says "Multi-line with sequence markers" while
diverging from §9 in six ways, and LoRa says "**Mandatory** fragmentation" while
declaring `supports_fragmentation: false` and implementing nothing. That is
owned by
`0850-thirteen-adapters-advertise-fragmentation-they-do-not-implement` and
`0850-irc-fragment-mode-is-not-rfc-0850-conformant`.

### What `max_payload_bytes` bounds differs per adapter — and that is downstream, not independent

Measured while building the constrained-carrier substrate. `max_payload_bytes`
is one `usize` and it bounds at least **five** different things:

| Bounds | Adapters |
| --- | --- |
| The envelope alone | `bluetooth`, `discord`, `lora`, `matrix`, `matrix-sdk`, `nostr` |
| Envelope **+ payload**, in one datagram | `udp` |
| An attacker-declared **inbound** frame length | `quic` |
| A **character** limit | `bluesky`, `twitter`, `reddit`, `wechat`, `dingtalk`, `lark`, `qq`, `telegram` |
| Nothing at all | the remaining adapters |

**This is not an independent defect, and it should not be "fixed" at the
guards.** Each guard correctly bounds what its adapter actually transmits:
`udp` and `tcp` are the only two adapters that append the payload, and `udp`
is the only one whose guard counts it —

```rust
// crates/octo-adapter-udp/src/lib.rs:114-115
// RFC-0850 §8.9: transmit envelope + payload in one datagram.
let total = envelope_bytes.len() + payload.len();
```

— while the six envelope-only guards bind `_payload` unused, because those
adapters drop the payload.

So the divergence is a **consequence** of
`0850-adapters-drop-the-mesh-payload`. Making the six guards count a payload
they do not transmit would not make them correct; it would make them refuse
frames they would otherwise carry. The fix is to carry the payload, and the
guards follow.

## Acceptance Criteria

- [ ] `octo-adapter-bluetooth`'s `MAX_PAYLOAD_BYTES` is **244**, matching the
      ratified v1.7.2 ruling, and its doc comment no longer says "typical".
      This one needs no RFC decision — the RFC already ruled.
- [ ] A test asserts the adapter's declared ceiling equals §8.5's for every
      carrier §8.5 names, so a future divergence fails rather than drifting.
- [ ] The **WebRTC** discrepancy (adapter 262_144 vs §8.5 65536) is resolved by
      an RFC decision, then the loser is corrected. Do not pick one in code.
- [ ] The **Webhook** and **QUIC** "Unlimited" rows are resolved: either §8.5
      states the real ceiling, or the adapters' 1 MiB cap is raised. An
      "Unlimited" row above a finite adapter cap is a contradiction either way.
- [ ] §8.5's Max Payload column states what it measures — payload ceiling or
      carrier line limit — so IRC's 480 and the table's 512 are not read as a
      contradiction, or IRC's row is corrected to 480.
- [ ] The twelve adapters with no §8.5 row are either given one or explicitly
      declared out of §8.5's scope.
- [ ] **The unit is resolved.** `CapabilityReport.max_payload_bytes` either
      holds bytes for all twenty-five adapters, or a second field carries the
      character ceiling. Seven adapters currently return a character count from
      a field named bytes, and `PayloadTooLargeError` reports it as a byte
      ceiling.
- [ ] The platform table's Bluesky and Twitter byte estimates are corrected or
      removed. "300 graphemes (~221B)" and "280 chars (~206B)" are below the
      UTF-8 minimum for the character counts they state, so they cannot be
      ceilings; if they are measured averages, they do not belong in a column
      headed **Max Payload**.
- [ ] **RFC-0858 §2.7.7 is corrected in step, and it needs more than a figure
      update.** It does not merely cite the same numbers — it **promotes the
      impossible parenthetical estimates to byte ceilings**. §2.7.7 states
      "The platform table states three further ceilings in **bytes** —
      **Twitter (~206 bytes)**, **Bluesky (~221 bytes)** and **UDP (65535
      bytes)** — and the rest in **characters**", and it then excludes Twitter
      and Bluesky from onion routes on that byte basis. But RFC-0850's platform
      table states them as **"280 chars (~206B)"** and **"300 graphemes
      (~221B)"**. So the two RFCs classify the same two carriers differently:
      RFC-0850 in characters, RFC-0858 in bytes, with RFC-0858 deriving its
      byte figure from the estimate this mission shows is below the UTF-8
      minimum. Correcting RFC-0850 alone leaves RFC-0858 building an exclusion
      rule on the number being withdrawn.
- [ ] RFC-0858 §2.7.7's five-carrier exclusion list is re-derived once the
      units are settled. It currently reads "**Twitter** (~206 bytes),
      **Bluesky** (~221), **BLE** (244), **LoRa** (256) and **IRC** (512) are
      all below the 1686-byte threshold at `H = 2`". Two of those five are
      byte figures taken from character limits, and IRC's 512 is the line limit
      rather than the 480-byte payload ceiling the adapter computes.

## Must Not Happen

- **Do not change `octo-adapter-bluetooth` to anything other than 244.** The
  value is ratified; 512 is the number v1.7.2 removed.
- **Do not resolve WebRTC, Webhook or QUIC in code.** Each is a question about
  what the carrier really supports, and the RFC table is the normative record.
- **Do not treat §8.5 as optional because twelve adapters are absent from it.**
  An absent row is a gap in the document, not permission for the adapter to
  choose.
- **Do not fold this into the fragmentation-overclaim mission.** This is about
  **ceilings and units**; that one is about **capability flags**. They are
  separately claimable and separately reviewable.
- **Do not "fix" the seven character-count adapters by multiplying by a
  bytes-per-character factor.** A character count is a carrier limit and a byte
  count is a payload limit; they are different quantities, and a fixed factor is
  wrong for every encoding. Decide which the field means, then make all
  twenty-five say the same thing.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Why Bluetooth is the sharp finding

v1.7.2 is unusually explicit — it names the wrong value, the right value, the
reason the right value is right, and the two documents it corrected. A
ratified correction that reached two documents and not the code is the clearest
possible instance of "the document was fixed and the adapter was not". It also
shows the correction's blast radius was never checked against the tree.

### Verified

Every adapter's `max_payload_bytes` was read from its own source — including
the three (`telegram`, `telegram-mtproto`, `whatsapp`) that declare capabilities
outside `lib.rs` — and IRC's constant was resolved through
`IRC_MAX_LINE_BYTES` and `PRIVMSG_OVERHEAD_TYPICAL`. §8.5's table, the platform
table's BLE row, and both v1.7.2 and v1.7.3 version-history rows were read
directly.

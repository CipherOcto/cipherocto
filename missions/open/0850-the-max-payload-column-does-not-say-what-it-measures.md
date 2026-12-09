# Mission: 0850 The Max Payload Column Does Not Say What It Measures

> **RFC-0850's §3.1 platform table still carries a column headed "Max Payload"
> that the RFC never defines.** Its cells mix four units — bytes, characters,
> graphemes and "Unlimited" — and the number in the substrate field that
> mirrors it bounds at least **seven** different things depending on which
> adapter filled it in. `max_payload_unit` (added in RFC-0850 v2.1.0) settles
> the _unit_. It does not settle _what is measured_, and RFC-0850 v2.1.0 says
> so in its own version history: "**What the column measures is still
> undecided** — payload ceiling, carrier line limit, or whole-event size — and
> that question is owned by a mission, not settled here"
> (`rfcs/accepted/networking/0850-deterministic-overlay-transport.md:1670`).
> This is that mission.

## Status

Open

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — **§3.1 Broadcast
Domain**, the **Supported Platform Types** table (`Max Payload` column), and
**§8.5 Carrier-Specific Fragmentation**, whose replacement `Frame budget`
column is the one column in this RFC that _is_ defined. RFC-0858 §2.7.7
consumes the undefined column and is corrected in the same change.

## Dependencies

None blocking. Independent of
`0850-adapter-carrier-ceilings-disagree-with-rfc-0850`, which owns the
_values_ in the column; this mission owns what the column **measures**.

## Summary

### The column, and the four units in it

RFC-0850 §3.1's Supported Platform Types table is at
`rfcs/accepted/networking/0850-deterministic-overlay-transport.md:193-217`.
Its fourth column is headed `Max Payload` (`:193`) and holds:

| Unit as written | Rows                                                                                                                                                                      |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `bytes`         | Telegram 4096, Discord 2000, Matrix 65536, Nostr 65536, Signal 65536, IRC 512, Slack 40000, WhatsApp 65536, Bluetooth 244, LoRa 242, WebRTC 65536 (negotiated), UDP 65535 |
| `chars`         | Reddit 10000, WeChat 2048, DingTalk 20000, Lark 30000, QQ 2000, Twitter `280 chars (~206B)`                                                                               |
| `graphemes`     | Bluesky `300 graphemes (~221B)`                                                                                                                                           |
| `Unlimited`     | Webhook, NativeP2P, QUIC, TCP                                                                                                                                             |

Four units, one column, one heading.

### The RFC never says what the column measures

A literal search for `Max Payload` in RFC-0850 returns **two** occurrences in
the whole document:

- `:193` — the column header itself;
- `:1653` — the v1.7.0 version-history row, which names the column only to
  say that two _other_ columns were added beside it.

There is no definition, no normative sentence, and no cross-reference. The
only prose anywhere near it is §8.5's, and §8.5 defines a **different**
column: "**A carrier's only framing input is its frame budget, in
characters**" (`:792`), with the budget defined as "what the carrier accepts
for one frame, **after the carrier's own per-item overhead is subtracted**"
(`:794`). §8.5's table (`:798-803`) therefore reads `Frame budget | 244 chars`
for Bluetooth and `242 chars` for LoRa — characters, not bytes, and after
overhead. So RFC-0850 now contains one defined column (frame budget, in
characters, net of overhead) and one undefined column (Max Payload, in four
units, gross of nothing in particular), and the two are not reconciled.

### What the substrate number actually bounds — seven different things

`CapabilityReport.max_payload_bytes`
(`crates/octo-network/src/dot/adapters/mod.rs:85`) is one `usize`. What it
bounds differs per adapter. Measured by reading each adapter's send and
receive paths:

| What the number bounds                           | Adapters                                                                                                | Evidence                                                                                                                                                                                                                   |
| ------------------------------------------------ | ------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The **envelope alone**, as a send guard          | `discord`, `matrix`, `matrix-sdk`, `nostr`                                                              | `discord :326`, `matrix :296`, `matrix-sdk :1011`, `nostr :384` — each is `wire_bytes.len() > Self::max_payload_bytes()`; all four bind `_payload` unused (`discord :305`, `matrix :274`, `matrix-sdk :945`, `nostr :380`) |
| **Envelope + payload**, in one datagram          | `udp`                                                                                                   | `crates/octo-adapter-udp/src/lib.rs:125-135` — `let total = envelope_bytes.len() + payload.len();` guarded against `MAX_DATAGRAM_SIZE`                                                                                     |
| An **attacker-declared inbound** frame length    | `quic`, `tcp`                                                                                           | `quic :261-275` (`decode_frame_header`, `payload_len as usize > Self::max_payload_bytes()`); `tcp :124` (`frame_len > MAX_FRAME_SIZE`)                                                                                     |
| A §9.5 **frame budget in encoded characters**    | `bluetooth`, `lora`, `bluesky`, `twitter`                                                               | passed as `frame_budget` to `fragment_frame::frame_envelope` — `bluetooth :224-228`, `lora :293-297`, `bluesky :262-266`, `twitter :222-226`                                                                               |
| A **character or grapheme** limit on a text post | `bluesky`, `twitter`, `reddit`, `wechat`, `dingtalk`, `lark`, `qq`, `telegram`, `whatsapp`, `slack`     | declared units `Chars`/`Graphemes` at `bluesky :341`, `twitter :298`, `reddit :301`, `wechat :260`, `dingtalk :254`, `lark :267`, `qq :254`, `telegram adapter.rs :520`, `whatsapp adapter.rs :3202`, `slack :264`         |
| A **line limit minus per-call overhead**         | `irc`                                                                                                   | `MAX_PAYLOAD_PER_MSG = IRC_MAX_LINE_BYTES - PRIVMSG_OVERHEAD_TYPICAL` = `512 - (12 + 20)` = **480** (`crates/octo-adapter-irc/src/lib.rs:209,226-228`)                                                                     |
| **Nothing at all** — declared and never read     | `dingtalk`, `lark`, `p2p`, `qq`, `reddit`, `signal`, `slack`, `webhook`, `webrtc`, `wechat`, `whatsapp` | `Self::max_payload_bytes()` appears exactly once in each of these crates, inside `capabilities()`                                                                                                                          |

Two rows overlap deliberately: `bluesky` and `twitter` appear twice because
their number is _both_ a character/grapheme limit and the `frame_budget` they
hand to §9.5 — which is exactly the conflation this mission exists to
resolve.

`CeilingUnit`'s own doc comment agrees the number is overloaded, in weaker
terms: "the same `usize` meant at least five different things across the
adapters — sometimes a byte ceiling, sometimes a character count"
(`mod.rs:39-41`).

### IRC is the clean instance, and it is worse than a wrong number

`octo-adapter-irc` computes 480 from the 512-byte **line** limit after
`PRIVMSG <channel> :` and CRLF. Its own comment says the constant is "for the
`CapabilityReport`" and "assumes a typical 20-char channel name", and that
"for longer names the per-call `max_payload_for_channel` returns a smaller
payload. **Use the constant only for advertising the _typical_ limit to
callers, not for splitting**" (`irc :222-228`). The send path does use the
per-call function (`irc :1165`).

So §3.1's `512 bytes` for IRC is a **line** limit, while Telegram's
`4096 bytes` is a **base64-encoded-envelope-text** limit
(`telegram adapter.rs :510-519`) and UDP's `65535 bytes` is a **protocol
datagram maximum** the adapter does not use — `MAX_DATAGRAM_SIZE` is **1400**
("MTU-safe", `udp :21-22`). **A reader sizing a payload from §3.1 alone
overshoots IRC by 32 bytes and UDP by 61,135.**

### The two Telegram adapters disagree with each other, and with `CeilingUnit`

- `octo-adapter-telegram` declares `max_payload_bytes: 4096` with
  `CeilingUnit::Chars` (`telegram adapter.rs :515,520`), and its own comment
  records the uncertainty: "UNCERTAIN between code points and UTF-16 code
  units: Telegram documents 4096 'characters' and the tree does not pin
  which" (`:517-519`).
- `octo-adapter-telegram-mtproto` declares the same 4096 with
  `CeilingUnit::Bytes`, on the stated ground that "`TELEGRAM_TEXT_BYTES`
  documents its unit explicitly: BYTES, not characters"
  (`telegram-mtproto adapter.rs :1013-1015`).
- `CeilingUnit::Utf16Units` is documented as "UTF-16 code units, **which is
  what Telegram enforces**: an emoji outside the BMP costs two"
  (`mod.rs:53-54`) — a third answer, and no adapter uses the variant.

Three sources, three answers, for one platform's 4096.

### The RFC's own byte estimates are below the UTF-8 minimum

§3.1 gives Bluesky `300 graphemes (~221B)` (`:208`) and Twitter
`280 chars (~206B)` (`:209`). **A UTF-8 string cannot have fewer bytes than
characters** — every character is at least one byte — so 300 graphemes
require at least 300 bytes and 280 chars at least 280. Both parentheticals
are impossible as ceilings.

They read as **measured averages** of real posts. An average is not a
maximum, and the column is headed **Max Payload**.

### RFC-0858 §2.7.7 builds an exclusion rule on the withdrawn number

RFC-0858 §2.7.7 promotes both parentheticals to **byte ceilings**:

> The platform table states three further ceilings in **bytes** —
> **Twitter (~206 bytes)**, **Bluesky (~221 bytes)** and **UDP (65535
> bytes)** — and the rest in **characters**
> (`rfcs/accepted/networking/0858-onion-relay-routing.md:1759-1761`)

and then excludes carriers on that byte basis:

> **Five carriers are below the exclusion threshold at every permitted hop
> count** — **Twitter** (~206 bytes), **Bluesky** (~221), **BLE** (244),
> **LoRa** (256) and **IRC** (512) are all below the 1686-byte threshold at
> `H = 2` … All five are **excluded from onion routes** (`:1764-1767`)

Three defects in that list, all live:

1. **Twitter and Bluesky** are excluded on byte figures derived from the
   impossible parentheticals. Correcting RFC-0850 alone leaves RFC-0858
   excluding two carriers on a number that no longer exists.
2. **LoRa is 256** in RFC-0858 and **242** in RFC-0850 §3.1 (`:206`), which
   corrected it in v2.1.0 (`:1670`). The exclusion still holds — 242 < 1686 —
   but the two RFCs now state different numbers for the same carrier.
3. **IRC's 512** is the line limit, not the 480-byte ceiling the adapter
   computes, and §2.7.7 also attributes its whole ceiling list to
   "**RFC-0850 §8.5** ('Carrier-Specific Fragmentation')" (`:1742-1745`) —
   a table RFC-0850 v2.0.0 **withdrew**: "**The former per-carrier 'Fragment
   Strategy' column is withdrawn**" (RFC-0850 `:807`). §2.7.7's premise that
   "the two tables now agree" (`:1746`) is false against RFC-0850 as it
   stands: §8.5 no longer carries a Max Payload column at all.

### Row coverage: the gap moved, it did not close

RFC-0850 v2.0.0 replaced §8.5's thirteen-carrier ceiling table with a
four-row frame-budget table (`:798-803`: Bluetooth, LoRa, Twitter, Bluesky),
and §8.5 now defers to the adapters for everyone else: "A carrier's budget is
its adapter's declared ceiling; where that declaration and this RFC's former
table disagreed, the divergence is tracked as an open mission rather than
papered over here" (`:805`).

Against **§3.1's** platform table, 23 platform types are named and **two**
adapters have no row at all: `matrix-sdk` (65,536) and `telegram-mtproto`
(4096). Against **§8.5's** frame-budget table, **21 of 25** adapters have no
row.

### What `max_payload_unit` did and did not settle

`max_payload_unit` exists (`mod.rs:86-89`) and a gate requires every adapter
to declare it explicitly
(`crates/octo-cli/tests/security_regressions.rs:6013`). **The gate is
currently red.** Running
`cargo test -p octo-cli --test security_regressions every_adapter_declares_the_ceiling_unit_explicitly`
at `2be618a4d` fails with:

```
these adapters do not set `max_payload_unit` inside `capabilities()`.
[…]: ["…/octo-adapter-bluetooth/src/lib.rs",
      "…/octo-adapter-lora/src/lib.rs",
      "…/octo-adapter-webrtc/src/lib.rs"]
```

All three rely on `..Default::default()` (`bluetooth :311`, `lora :411`,
`webrtc :235`), which reports `CeilingUnit::Bytes` — the derived default
(`mod.rs:65-66`).

**This mission is not about the unit.** The unit answers "bytes or
characters?". It does not answer "the envelope, the envelope plus the
payload, the encoded frame, the line, or the inbound length field?" — which
is the question the column's heading poses and the seven-row table above
shows is unanswered.

## Acceptance Criteria

- [ ] RFC-0850 §3.1's `Max Payload` column **states what it measures**, in
      the same terms §8.5 already uses for its own column: what is bounded,
      in which unit, before or after the carrier's per-item overhead. A
      column whose cells are `4096 bytes`, `280 chars (~206B)` and
      `Unlimited` cannot be read without that sentence.
- [ ] Every row of §3.1 is consistent with that sentence, and the four
      `Unlimited` rows are resolved — either a real ceiling or an explicit
      "no ceiling is specified, and the adapter's cap is a local policy".
- [ ] The Bluesky and Twitter parenthetical byte estimates are **corrected or
      removed**. `300 graphemes (~221B)` and `280 chars (~206B)` are below
      the UTF-8 minimum for the character counts they state, so they cannot
      be ceilings; if they are measured averages they do not belong in a
      column headed **Max**.
- [ ] **RFC-0858 §2.7.7's exclusion list is re-derived in the same change.**
      Its five-carrier list currently reads Twitter (~206), Bluesky (~221),
      BLE (244), LoRa (256) and IRC (512); two of those are byte figures
      taken from character limits, one is a stale LoRa value (RFC-0850 says
      242), and one is IRC's line limit rather than the adapter's 480. The
      list also cites "RFC-0850 §8.5" for ceilings §8.5 no longer carries.
- [ ] The **two** adapters with no §3.1 row — `matrix-sdk` and
      `telegram-mtproto` — are either given one or explicitly declared out
      of §3.1's scope. The **21** adapters with no §8.5 frame-budget row are
      either given one or covered by §8.5's stated deference to the
      adapter's declaration, in terms a reader can act on.
- [ ] `CeilingUnit::Utf16Units`'s doc comment (`mod.rs:53-54`) and
      `octo-adapter-telegram`'s `Chars` declaration
      (`telegram adapter.rs :520`) are reconciled. `CeilingUnit` asserts
      Telegram enforces UTF-16 code units; the adapter says it does not know;
      no adapter uses the variant.
- [ ] The `max_payload_unit` gate is **green**. Bluetooth, LoRa and WebRTC
      currently fail it by inheriting the `Bytes` default.
- [ ] IRC's `512` in §3.1 and RFC-0858 §2.7.7 is reconciled with the
      adapter's 480, or §3.1's IRC row is corrected to state the line limit
      and the payload ceiling separately.

## Must Not Happen

- **Do not "fix" the character-count adapters by multiplying by a
  bytes-per-character factor.** A character count is a carrier limit and a
  byte count is a payload limit; they are different quantities, and a fixed
  factor is wrong for every encoding. Decide what the column measures, then
  make every row say the same thing.
- **Do not treat `max_payload_unit` as the answer to this mission.** It is
  the unit, not the referent. An adapter can declare `Bytes` correctly and
  still be bounding the wrong object — `udp` declares `Bytes`
  (`udp :227`) and bounds envelope **plus** payload, while `nostr` declares
  `Bytes` (`nostr :473`) and bounds the envelope **alone**.
- **Do not resolve the impossible byte estimates by deleting the carriers.**
  Twitter and Bluesky have real limits; the defect is the estimate, not the
  row.
- **Do not correct RFC-0850 and leave RFC-0858 §2.7.7 standing.** An
  exclusion rule derived from a withdrawn number is the same defect one
  document away.
- **Do not fold this into
  `0850-adapter-carrier-ceilings-disagree-with-rfc-0850`.** That mission
  owns whether the numbers are _right_. This one owns what the numbers
  _measure_, which is upstream of it.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Why this is upstream of the neighbouring mission

`0850-adapter-carrier-ceilings-disagree-with-rfc-0850` compares each
adapter's declared ceiling against §8.5's. That comparison is only
well-formed once both sides measure the same object. Today they do not:
`octo-adapter-bluetooth` passes its 244 to `frame_envelope` as an encoded
**character** budget (`bluetooth :224-228`), §3.1 states 244 **bytes**
(`:205`), and §8.5 states 244 **chars** (`:800`). Three columns, one number,
two units, and two referents.

### The Bluetooth and LoRa comments cite a withdrawn column

Both adapters justify their `supports_fragmentation: true` by quoting §8.5's
removed Fragment Strategy column:

- `bluetooth :298-303` — "RFC-0850 §8.5's 'Multi-advertisement reassembly'",
  and "which contradicted §8.5's strategy column";
- `lora :399-404` — "RFC-0850 §8.5 lists LoRa as 'Mandatory fragmentation,
  duty-cycle aware'", and the same "strategy column".

RFC-0850 v2.0.0 withdrew that column (`:807`, version-history row `:1668`).
The declarations may still be right; the citations are not.

### Verified

Read against the tree at `2be618a4d` on `next`: RFC-0850 §3.1's table and
§8.5's replacement table and both version-history rows; the literal
occurrence count of `Max Payload` in RFC-0850; `CapabilityReport` and
`CeilingUnit` in `crates/octo-network/src/dot/adapters/mod.rs`; every one of
the 25 adapters' `capabilities()` and the enforcement site (or absence) of
its ceiling; IRC's `MAX_PAYLOAD_PER_MSG` arithmetic; UDP's `MAX_DATAGRAM_SIZE`
and its envelope-plus-payload guard; QUIC's and TCP's inbound length checks;
the four `frame_envelope` call sites; RFC-0858 §2.7.7's two quoted passages;
and the failing `max_payload_unit` gate, run directly.

**Not verified:** the platforms' published limits. This RFC cannot verify
them and neither can this mission — that is why §8.5 now records the
adapters' declarations as declarations (`:805`).

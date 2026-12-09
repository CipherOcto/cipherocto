# Mission: 0850 Adapter Carrier Ceilings Disagree With RFC-0850 §8.5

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

## Must Not Happen

- **Do not change `octo-adapter-bluetooth` to anything other than 244.** The
  value is ratified; 512 is the number v1.7.2 removed.
- **Do not resolve WebRTC, Webhook or QUIC in code.** Each is a question about
  what the carrier really supports, and the RFC table is the normative record.
- **Do not treat §8.5 as optional because twelve adapters are absent from it.**
  An absent row is a gap in the document, not permission for the adapter to
  choose.
- **Do not fold this into the fragmentation-overclaim mission.** This is about
  **ceilings**; that one is about **capability flags**. They are separately
  claimable and separately reviewable.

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

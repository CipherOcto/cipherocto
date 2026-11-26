---
name: 0858e-orr-protocol-features
description: "Carries the eight feature items of RFC-0858's future work that change no byte on the wire: a threat-level rule for choosing a route's hop count, Vuvuzela-style decoy messaging, a Riffle-style verifiable shuffle, LoRa and Bluetooth for physical-layer privacy, GPU-accelerated onion construction, zero-knowledge relay proofs, onion-wrapped proof submission, and adaptive cover traffic. Each is named in one line by the RFC and not specified by it, so each needs the RFC to specify it before it can be built. Blocked on that specification, because the decision belongs to the RFC and not to a mission. One of them, the LoRa and Bluetooth integration, is blocked twice over: both carriers are excluded from onion routes by the carrier-ceiling rule, so it needs a change outside this RFC before it can start."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-26T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0858
    - RFC-0850
    - RFC-0854
---

# Mission `0858e-orr-protocol-features`

> **DEFERRED — blocked on RFC-0858 specifying each item.**
>
> The work below is listed and ready. It must not be implemented before the RFC specifies it,
> because each item is named in a single line by RFC-0858's §Future Work and **not specified**
> by it, and a feature built from a one-line description is a feature nobody reviewed. Per
> `docs/BLUEPRINT.md` §Mission Lifecycle, "Deferred" is the state for an upstream blocker, and
> an RFC that has not yet decided what a feature is, is one of the named triggers.

## Status

Deferred (2026-11-26) — pending RFC-0858 specifying the items it names. Move to
`missions/open/` when the specifications land.

## RFC

RFC-0858 (Networking): Onion Relay Routing (ORR) — **Accepted** (2026-11-26). The revision is
RFC-0858's own `version:`; this record does not repeat it.

## Why this is deferred, and what would lift it

**These eight items change no byte on the wire.** They are features, not amendments to the
protocol's format, and that is what separates them from the five items in mission `0858c`. It
is also why none of them needs a wire-version bump.

**They are still not buildable.** RFC-0858 names each of them in one line. What a one-line
name does not carry is the thing an implementation needs: what the feature is, what it costs,
what it interacts with, and what it must not be mistaken for. **F1, F2, F3, F5, F6, F7 and F8
each need the RFC to specify them before they are implementable**, and the specification
belongs to the RFC.

**The lift condition, stated once:** RFC-0858 is amended to specify each item it takes up, and
the amendment is reviewed adversarially under `docs/BLUEPRINT.md` §RFC Process.

## The items

| Item | What the RFC says                                                                                                                                                                                                                                                                                                                                                              | What it needs before it can be built                                                                                                                                                                                             |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F1   | Threat-level-driven **selection** of a route's hop count. The item used to read "variable-length onion routes", but the onion's routes are **already** variable-length — `hop_count` is 2 to 8 on the wire — so what is missing is not variability but a **rule that picks** the hop count from a threat level.                                                                | The threat levels themselves, and the mapping from a level to a hop count.                                                                                                                                                       |
| F2   | Vuvuzela-style decoy messaging for stronger traffic analysis resistance.                                                                                                                                                                                                                                                                                                       | The decoy schedule, and what the adversary against it is.                                                                                                                                                                        |
| F3   | Riffle-style verifiable shuffle for mixnet integration.                                                                                                                                                                                                                                                                                                                        | The mixnet it integrates with, and the shuffle's proof.                                                                                                                                                                          |
| F4   | Integration with LoRa/Bluetooth for physical-layer privacy.                                                                                                                                                                                                                                                                                                                    | **See the dependency below — both carriers are excluded from onion routes today.**                                                                                                                                               |
| F5   | GPU-accelerated onion construction for high-throughput gateways.                                                                                                                                                                                                                                                                                                               | The construction's API, and what "accelerated" means for the crate's dependency set.                                                                                                                                             |
| F6   | Zero-knowledge relay proofs (prove forwarding). The goal the item used to name — prove forwarding **without revealing hop index** — was wrong: the hop index is **already public**, a cleartext field of the hop record, and section 2.3 states that the relay's position is public by construction. There is nothing to conceal, and a proof here would prove **forwarding**. | The proof system, and the statement of what it proves. A proof that also **concealed** the hop index would change the hop record's layout and therefore the wire version — which this item, unlike F9 through F13, does not say. |
| F7   | Onion-wrapped ZK proof submission (RFC-0854 integration).                                                                                                                                                                                                                                                                                                                      | The wrapping, and what RFC-0854's proof submission carries inside it.                                                                                                                                                            |
| F8   | Adaptive cover traffic based on observed network conditions.                                                                                                                                                                                                                                                                                                                   | What is observed, and what the adaptation may change.                                                                                                                                                                            |

### F4's second blocker — the carriers are excluded

**This is the one item in the tranche that cannot be built by an RFC-0858 amendment alone.**
RFC-0858's carrier-ceiling rule excludes **five** carriers from onion routes at every permitted
hop count, because each is below the **1342-byte** threshold at the minimum route of two hops:
**Twitter** (~206 bytes), **Bluesky** (~221), **BLE** (244), **LoRa** (256) and **IRC** (512).
**Two of those five are the carriers F4 names.** An onion envelope cannot be carried over BLE or
LoRa today, so "integration with LoRa/Bluetooth" has no carrier to integrate with.

**Building F4 therefore needs a change outside this RFC**: either RFC-0850's carrier ceilings
move, or the onion's minimum envelope size moves — and the second of those is a wire change,
which would put F4 in the tranche mission `0858c` governs. **That dependency is recorded here
so that F4 is not picked up on the strength of its one-line description.**

## Acceptance criteria

### The tranche

- [ ] RFC-0858 has been amended to specify each item it takes up, and each specification is
      reviewed adversarially under `docs/BLUEPRINT.md` §RFC Process.
- [ ] Each specification states **what the feature is**, **what it costs**, and **what it must
      not be mistaken for** — the three things a one-line name does not carry.
- [ ] **No byte on the wire changes.** The wire version stays `0x0105`, and the §Compatibility
      entry says so.

### F1 — the hop count rule

- [ ] The threat levels are enumerated, and the mapping from a level to a `hop_count` is stated.
- [ ] The rule is stated as living **beside** the existing hop count's range, not as a change
      to it: `hop_count` is 2 to 8 on the wire, and the onion's routes are already
      variable-length.

### F2 and F8 — the traffic-analysis items

- [ ] Each specification states the adversary it is aimed at and what it does **not** achieve.
      **The accepted protocol resists traffic analysis not at all**, and the cover traffic is a
      rate that does not resist it, so neither item may be recorded as closing that gap.

### F4 — the carrier integration

- [ ] **The carrier exclusion is lifted first**, by a change to RFC-0850's ceilings or to the
      onion's minimum envelope size. The exclusion list — Twitter, Bluesky, BLE, LoRa and IRC —
      is unchanged until it is.
- [ ] The specification states whether the integration needs a wire change, and if it does, the
      item moves to mission `0858c` and this mission says so.

### F6 — the relay proof

- [ ] The specification states that the proof proves **forwarding**, and does not claim to
      conceal the hop index, which is public by construction.
- [ ] If the proof is ever to conceal the hop index, the item **moves to mission `0858c`**, because
      that changes the hop record's layout and therefore the wire version.

## Out of scope

- **F9 through F13**, the five wire-changing items, are carried by mission `0858c`.
- **F14 and F15**, the source-local items, are carried by mission `0858d`.
- **The shipped code's defects**, which are carried by mission `0858b`.

## Claimant

_Unclaimed — this mission is deferred._

## Pull Request

_None — this mission is deferred._

## Notes

- **The wire version is `0x0105`** and does not move for this tranche, unless F4 or F6 turns out
  to need it, in which case the item moves to mission `0858c` and the wire version moves with it.
- **The RFC's own §Future Work is the authority on each item**, and this record does not restate
  it beyond what the table above needs to be actionable.

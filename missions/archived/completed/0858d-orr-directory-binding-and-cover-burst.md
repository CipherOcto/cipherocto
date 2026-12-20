---
name: 0858d-orr-directory-binding-and-cover-burst
description: "Carries the two RFC-0858 items F14 and F15, which RFC-0858 v1.115.0 specifies and which change the source's behaviour rather than the wire. F14 keeps the transport vector's domain_id and censorship_score source-local, states the reason and the comparability consequence, and makes RFC-0851 §6 the single home of the bandwidth_class range rule. F15 resolves the cover policy's meaningless Burst variant by removing it, because a burst detector that fires on an adversary's traffic is itself a side channel. Neither changes a byte on the wire. The specification and both adversarial reviews (Rounds 101 and 102) are complete; the implementation is this mission's work."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-26T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0858
    - RFC-0851
    - RFC-0860
---

# Mission `0858d-orr-directory-binding-and-cover-burst`

> **CLOSED (2026-12-20) — implemented and archived.**
>
> RFC-0858 v1.115.0 specifies both items, and each item has been through its own adversarial
> review — Round 101 for F14 and Round 102 for F15, recorded in RFC-0858. The mission moved
> from `missions/deferred/` to `missions/open/` on 2026-12-19, was claimed on 2026-12-20, and
> is closed with the implementation landed in `ca2378109`.

## Status

**Closed 2026-12-20.** Claimed (2026-12-20) by @mmacedoeu — RFC-0858 v1.115.0 specifies F14
and F15; Rounds 101 (F14) and 102 (F15) are recorded in the RFC. Implementation landed in
`ca2378109`; an adversarial code review found one LOW documentation mismatch in
`crates/octo-network/src/gdp/overlay_endpoint.rs` (fixed: the field comment now states the
RFC-0851 §6 0-to-255 range), with no CRITICAL/HIGH/MEDIUM finding. Acceptance criteria below
are satisfied. Archived to `missions/archived/completed/`.

## RFC

RFC-0858 (Networking): Onion Relay Routing (ORR) — **Accepted** (2026-11-26). The revision is
RFC-0858's own `version:`; this record does not repeat it. F14's specification is RFC-0858
§5.2 and §5.2.1 with RFC-0851 §6; F15's is RFC-0858 §2.5, §6.2 and §6.3.

## How this mission was lifted

**Neither item changes a byte on the wire.** F14 fixes the provenance of two source-side
inputs, and F15 removes a source-local policy variant. That is why this mission never needed a
wire-version bump.

The lift condition, stated once: RFC-0858 is amended to specify both items, and the amendment
is reviewed adversarially under `docs/BLUEPRINT.md` §RFC Process. **It is met.** RFC-0858
v1.115.0 carries the amendment; F14 went through its own adversarial review at Round 101 (one
MEDIUM — the mission-move claim before the move was executed — closed in the same revision,
plus LOW notes on citations and wording, also closed), and F15 went through its own adversarial
review at Round 102 with no substantive finding, after which its LOW notes were closed.

## The items, as RFC-0858 v1.115.0 specifies them

| Item | What the RFC now specifies                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | What this mission implements                                                                                                                                                                                           |
| ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F14  | The transport vector's `domain_id` and `censorship_score` **remain source-local**, because no published source exists to bind them to: RFC-0851's `GatewayAdvertisement`/`OverlayEndpoint` publish no per-hop `domain_id`, and neither RFC-0851 nor RFC-0860's `RelayScore` publishes a censorship score; adding one would change RFC-0851's advertisement format. §5.2.1 corrects the earlier false claim that the values do not travel (they travel encrypted in the instruction block, §2.7.3, and the hop checks them against the root at §3.2 step 12), states why the source-local provenance does not break interoperability, and states the comparability consequence binding would have introduced and that this revision deliberately does not introduce. The `bandwidth_class` range rule is stated once in RFC-0851 §6 (0 to 255 inclusive, reject rather than truncate) and both RFCs cite it. | Reject an endpoint whose `bandwidth_class` exceeds 255 rather than truncating it; keep the two fields source-local and stable for the route lifetime; align the doc comments with §5.2.1 and correct the travel claim. |
| F15  | `CoverPolicy::Burst { sensitivity }` is **removed** from the enum (three variants remain: `Constant`, `Proportional`, `Disabled`). A burst model is a timing model, and a burst detector that fires on an adversary's traffic is itself a side channel (§6.2, §6.3, §2.5); the variant is deleted cleanly with no compatibility alias and no wire byte changes.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | Remove the variant and every arm, test and doc comment that carries it in `crates/octo-network/src/orr/cover_traffic.rs` and its callers.                                                                              |

### Type Coverage

This mission adds no specification type. It changes what two of the transport vector's fields
mean, and removes a policy variant whose field had no meaning.

| RFC item                                              | Carried by | Where the change lands                                                                             |
| ----------------------------------------------------- | ---------- | -------------------------------------------------------------------------------------------------- |
| `TransportVector` — §5.2, and the root over it — §2.6 | F14        | The provenance of `domain_id` and `censorship_score`, and the rejection of `bandwidth_class` > 255 |
| `CoverPolicy::Burst { sensitivity }` — §2.5           | F15        | The variant's removal, and the three remaining variants                                            |
| The cover traffic's rate — §6.2, §6.3                 | F15        | Unchanged for the three remaining variants                                                         |
| The published test vectors — §Test Vectors            | none       | Neither item changes a byte, so no vector is recomputed                                            |

**Nothing is unaccounted for.** This mission carries F14 and F15; each of RFC-0858's
future-work items is carried by exactly one of the three missions `0858c`, `0858d` and `0858e`
(`0858c` and `0858e` remain deferred).

## Acceptance criteria

### F14 — transport vector provenance and range

- [x] `crates/octo-network/src/orr/route.rs` and any conversion from RFC-0851's `OverlayEndpoint`
      reject an endpoint whose `bandwidth_class` exceeds 255 rather than truncating it, matching
      RFC-0851 §6 and RFC-0858 §5.2.1.
- [x] `domain_id` and `censorship_score` stay source-local opaque values, held stable for a
      route's lifetime; no code path reads either from RFC-0851 or RFC-0856.
- [x] The doc comments in `route.rs` and `types.rs` state the source-local provenance and the
      corrected rule that the two values travel encrypted in the instruction block (§2.7.3); no
      live comment repeats the withdrawn "neither value travels" claim.
- [x] The `transport_vector_root` encoding and `TransportVector` field widths are unchanged,
      and no wire byte changes.

### F15 — the burst variant removed

- [x] `CoverPolicy::Burst { sensitivity }` is removed from
      `crates/octo-network/src/orr/cover_traffic.rs`, including `validate`,
      `exceeds_overhead_target`, `cover_rate_for_policy`, the crate's re-exports, and the tests
      that construct it; no compatibility alias is added.
- [x] The module and function doc comments no longer describe a four-variant enum or say the
      variant is carried to Future Work; the cover-rate formula and the three remaining variants
      are unchanged.
- [x] No wire byte or version byte changes; search the tree for live `CoverPolicy::Burst`
      references and confirm only historical records and mission notes remain.

### The tranche

- [x] Each item has been through **its own adversarial review** under `docs/BLUEPRINT.md`
      §RFC Process, and the review record names the item it reviewed: RFC-0858 Round 101
      (F14) and Round 102 (F15).
- [x] **No byte on the wire changes.** The wire version stays `0x0106`, and RFC-0858
      §Compatibility v1.115.0 says so.

## Implementation Guide

`docs/07-developers/networking-implementation-guide.md` — the companion guide. **The RFC's own
text is the authority on the rules**, and where the two differ, the RFC wins. The guide was
corrected in RFC-0858's round 94, which found that its Rust example did not compile and was
weaker than the shipped code.

The code these items land in:

- `crates/octo-network/src/orr/route.rs` — the transport vector, the root computed over it, and
  the `bandwidth_class` rejection
- `crates/octo-network/src/orr/types.rs` — the route id, which is bound to that root, and the
  `TransportVector` / `OnionDomain` types carrying `CoverPolicy`
- `crates/octo-network/src/orr/cover_traffic.rs` — the cover policy enum and the rate it
  produces; remove `Burst`
- `crates/octo-network/src/orr/session.rs` — the route's key material, which the route id keys

**RFC-0858 §5.2.1 and §2.5 are the authority for the two decisions**; do not re-open whether to
bind the fields or to define a burst model. Mission `0858b` holds the shipped code's remaining
defects and is the predecessor.

## Out of scope

- **F9 through F13**, the five wire-changing items, are carried by mission `0858c`.
- **F1 through F8**, the feature items, are carried by mission `0858e`.
- **The shipped code's defects**, which are carried by mission `0858b`.

## Claimant

@mmacedoeu (claimed 2026-12-20; closed 2026-12-20)

## Pull Request

_None — implementation landed locally on `next` in `ca2378109`; no pull request opened._

## Notes

- **The wire version is `0x0106`** and does not move for this mission. That is what makes it
  different from `0858c`, and it is why no migration entry is required.
- **RFC-0858 v1.115.0 is the authority on each item**, and this record does not restate it
  beyond what the table above needs to be actionable.
- **Implementation notes (2026-12-20).** F14 lands as
  `transport_vector_from_overlay_endpoint` in `route.rs` with a `TransportVectorError` that
  rejects `bandwidth_class` above 255, and as provenance/travel doc comments in `route.rs` and
  `types.rs`. F15 deletes `CoverPolicy::Burst` and its arms and tests in `cover_traffic.rs`;
  no compatibility alias is added and `PROTOCOL_VERSION` remains `0x0106`.

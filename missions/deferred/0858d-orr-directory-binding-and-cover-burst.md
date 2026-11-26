---
name: 0858d-orr-directory-binding-and-cover-burst
description: "Carries the two future-work items of RFC-0858 that change the source's behaviour rather than the wire. F14 binds the transport vector's domain_id and censorship_score to gateway-directory data, so the transport vector root, and therefore the route id, becomes a function of published data rather than of the source's own choices. F15 gives the cover policy's Burst variant a burst model, so its sensitivity field means something. Neither changes a byte on the wire, but RFC-0858 says F14 needs its own adversarial review, because binding the fields makes two sources' route ids comparable in a way they currently are not. Blocked on that review, because the choice belongs to the RFC review and not to a mission."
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

> **DEFERRED — blocked on the adversarial review F14 requires.**
>
> The work below is specified and ready. It must not be implemented before RFC-0858 has been
> amended and the amendment reviewed, because F14 changes what the route id is a function of,
> and RFC-0858 says it "would need its own adversarial review because it would make two
> sources' route ids comparable in a way they currently are not". Per `docs/BLUEPRINT.md`
> §Mission Lifecycle, "Deferred" is the state for an upstream blocker, and a governance
> decision is one of the named triggers.

## Status

Deferred (2026-11-26) — pending the adversarial review F14 requires. Move to
`missions/open/` when RFC-0858 has been amended to specify both items.

## RFC

RFC-0858 (Networking): Onion Relay Routing (ORR) — **Accepted** (2026-11-26). The revision is
RFC-0858's own `version:`; this record does not repeat it.

## Why this is deferred, and what would lift it

**Neither of these two items changes a byte on the wire.** F14 changes the source's **inputs**,
and F15 gives a source-local policy variant a meaning. That is what separates them from the
five items in mission `0858c`, and it is why this mission is not blocked on a wire-version
bump.

**F14 is still blocked**, on its own review. RFC-0858's words: binding the two fields to the
gateway directory "would make the root — and therefore the route id — a function of published
data rather than of the source's own choices, which is a stronger and more auditable property.
It changes the source's inputs, not the wire, but it would need its own adversarial review
because it would make two sources' route ids comparable in a way they currently are not."

**The lift condition, stated once:** RFC-0858 is amended to specify both items, and the
amendment is reviewed adversarially under `docs/BLUEPRINT.md` §RFC Process.

## The items

| Item | What the RFC says                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | What the RFC leaves open                                                                                                                                                                                                  |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F14  | Binding the transport vector's `domain_id` and `censorship_score` to directory data. The round-12 cross-RFC interface pass found that two of the five fields the pinned `transport_vector_root` is computed over have **no published source** in RFC-0851 or RFC-0860, and that a third — `bandwidth_class` — has a `u16`/`u8` width conflict with RFC-0851. v1.4.7 states the provenance that exists, fixes the width rule, and declares the two fields source-local on the grounds that nothing off the wire depends on them. | Whether the fields are bound to the directory or stay source-local, and what the comparison of two sources' route ids then means.                                                                                         |
| F15  | A burst model for cover traffic. The round-12 operator lens found that `CoverPolicy::Burst { sensitivity }` has **no defined behaviour**: section 6.3 states in terms that the RFC specifies no burst model and no detection threshold, so the variant's `sensitivity` field has no meaning. v1.4.7 states that the variant selects **no cover traffic in this revision**.                                                                                                                                                      | What counts as a burst, over what window, and what `sensitivity` scales. RFC-0858 says a burst model "would need its own review, because a burst detector that fires on an adversary's traffic is itself a side channel". |

### Type Coverage

This mission adds no specification type. It changes what two of the transport vector's fields
mean, and gives a policy variant a behaviour.

| RFC item                                              | Carried by | Where the change lands                                                                       |
| ----------------------------------------------------- | ---------- | -------------------------------------------------------------------------------------------- |
| `TransportVector` — §5.2, and the root over it — §2.6 | F14        | The provenance of `domain_id` and `censorship_score`, and what the route id is a function of |
| `CoverPolicy::Burst { sensitivity }` — §2.5           | F15        | The variant's behaviour, and what `sensitivity` scales                                       |
| The cover traffic's rate — §6.2, §6.3                 | F15        | The rate's definition, if a burst model changes it                                           |
| The published test vectors — §Test Vectors            | none       | Neither item changes a byte, so no vector is recomputed                                      |

**Nothing is unaccounted for.** The two items this mission carries are F14 and F15, and each of
RFC-0858's fifteen future-work items is carried by exactly one of the three deferred missions.

## Acceptance criteria

### F14 — the transport vector's provenance

- [ ] RFC-0858 has been amended to state **whether** `domain_id` and `censorship_score` are bound
      to gateway-directory data or remain source-local, and the amendment gives the reason.
- [ ] If they are bound, the amendment states the consequence plainly: **the transport vector
      root, and therefore the route id, becomes a function of published data** rather than of
      the source's own choices, which is a stronger and more auditable property — **and two
      sources' route ids become comparable in a way they currently are not.** The review has
      considered that comparability, which is the reason RFC-0858 requires the review.
- [ ] If they stay source-local, the amendment says **why** nothing off the wire depends on them
      still holds, since the fields are inside the pinned root.
- [ ] The `bandwidth_class` width rule RFC-0851 conflicts with is stated in one place, and the
      two RFCs agree on it.

### F15 — the burst model

- [ ] RFC-0858 has been amended to specify **what counts as a burst**, **over what window**, and
      **what `sensitivity` scales**.
- [ ] The amendment states the side channel RFC-0858 names: **a burst detector that fires on an
      adversary's traffic is itself a side channel.**
- [ ] `CoverPolicy::Burst`'s behaviour is defined, or the variant is removed. A variant whose
      field has no meaning is the defect F15 exists to close.

### The tranche

- [ ] Each item has been through **its own adversarial review**, under `docs/BLUEPRINT.md`
      §RFC Process, and the review record names the item it reviewed.
- [ ] **No byte on the wire changes.** The wire version stays `0x0105`, and the §Compatibility
      entry says so.

## Implementation Guide

`docs/07-developers/networking-implementation-guide.md` — the companion guide. **The RFC's own
text is the authority on the rules**, and where the two differ, the RFC wins. The guide was
corrected in RFC-0858's round 94, which found that its Rust example did not compile and was
weaker than the shipped code.

The code these items would land in:

- `crates/octo-network/src/orr/route.rs` — the transport vector, and the root computed over it
- `crates/octo-network/src/orr/types.rs` — the route id, which is bound to that root
- `crates/octo-network/src/orr/cover_traffic.rs` — the cover policy and the rate it produces
- `crates/octo-network/src/orr/session.rs` — the route's key material, which the route id keys

**Neither item may be started before the RFC specifies it.** Mission `0858b` holds the shipped
code's defects and is the predecessor.

## Out of scope

- **F9 through F13**, the five wire-changing items, are carried by mission `0858c`.
- **F1 through F8**, the feature items, are carried by mission `0858e`.
- **The shipped code's defects**, which are carried by mission `0858b`.

## Claimant

_Unclaimed — this mission is deferred._

## Pull Request

_None — this mission is deferred._

## Notes

- **The wire version is `0x0105`** and does not move for this tranche. That is what makes this
  mission different from `0858c`, and it is why no migration entry is required.
- **The RFC's own §Future Work is the authority on each item**, and this record does not restate
  it beyond what the table above needs to be actionable.

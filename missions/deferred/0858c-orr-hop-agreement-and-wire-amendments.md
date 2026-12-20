---
name: 0858c-orr-hop-agreement-and-wire-amendments
description: "Carries the five future-work items of RFC-0858 that change the wire. F9 gives the hop an ephemeral key so the protocol has forward secrecy, F10 hides the envelope's length, F11 authenticates the source of the destination layer, F12 lets the destination recognise a cover envelope, and F13 lets a relay enforce a mission domain. Each changes the hop record's layout or the destination descriptor's, so each lands with a wire-version bump, and RFC-0858 says each needs its own adversarial review. Blocked on that review and on the bump, because the wire format is frozen at 0x0105 and the choice between the options RFC-0858 leaves open belongs to the RFC review, not to a mission."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-26T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0858
    - RFC-0851
    - RFC-0853
    - RFC-0855
---

# Mission `0858c-orr-hop-agreement-and-wire-amendments`

> **DEFERRED — blocked on an adversarial review and a wire-version bump.**
>
> The work below is specified and ready. It must not be implemented while the wire format is
> frozen at `0x0105`, because every item here changes the protocol's observable bytes, and
> RFC-0858 says of each of them that it needs **its own adversarial review**. Per
> `docs/BLUEPRINT.md` §Mission Lifecycle, "Deferred" is the state for an upstream blocker, and
> a governance decision — which variant of a protocol to adopt, and what the next wire version
> is — is one of the named triggers.

## Status

Deferred (2026-11-26) — pending the adversarial review each item requires and the
wire-version bump that goes with it. Move to `missions/open/` when RFC-0858's next wire
version is agreed.

## RFC

RFC-0858 (Networking): Onion Relay Routing (ORR) — **Accepted** (2026-11-26). The revision is
RFC-0858's own `version:`; this record does not repeat it.

## Why this is deferred, and what would lift it

RFC-0858's §Future Work lists fifteen items. **Five of them change the wire.** F9 changes the
hop record, F11 changes the destination descriptor, F12 changes what the destination can
distinguish about an envelope, F13 changes the envelope's outer header, and F10 changes the
envelope length rule. **A wire change is not a mission's to make**: it is a decision about what
the protocol is, and RFC-0858 says of each of these five that it "needs its own adversarial
review". The review is the work of the RFC, and this mission is what the implementation reads
after it.

**The lift condition, stated once:** RFC-0858 is amended to specify each of the five items, the
amendment is reviewed adversarially under `docs/BLUEPRINT.md` §RFC Process, the wire version
is bumped from `0x0105`, and §Compatibility records the migration.

**The blocker is not the code.** The shipped code has none of the five, and the shipped code is
wrong in the ways mission `0858b` records. This mission starts **after** `0858b` lands, because
the five items are amendments to the protocol `0858b` implements.

## The items

Each item below is quoted in substance from RFC-0858's §Future Work. **The RFC does not choose
between the options it names, and this mission does not choose for it.**

| Item | What the RFC says                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | What the RFC leaves open                                                                                                                                                                                                                                                                                                              | Wire    |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------- |
| F9   | An ephemeral-ephemeral hop agreement, so that the protocol has forward secrecy. The relay contributes a per-message ephemeral key, published in the hop record, and the shared secret is computed from the two ephemerals; the relay's long-term key authenticates the relay's ephemeral rather than contributing to the secret. The weaker variant is a per-epoch relay ephemeral published in the gateway directory, which yields forward secrecy up to the relay's next epoch rotation.                                                                    | **Which variant** — per-message or per-epoch. RFC-0858 says "either changes the hop record's layout and therefore the wire version".                                                                                                                                                                                                  | changes |
| F10  | Envelope length hiding. The envelope's length is `320 + 370 x hop_count + payload` and is visible on the wire, so the payload length is public. A fixed-size envelope class — the payload rounded up to a bucket, with the padding inside the encrypted descriptor — would close it, at the cost of bandwidth.                                                                                                                                                                                                                                                | **The bucket size**, and the bandwidth cost that follows from it.                                                                                                                                                                                                                                                                     | changes |
| F11  | Source authentication of the destination layer. The exit relay holds the destination's static public key and `mac_key[exit]`, so it can mint a destination layer the destination accepts and substitute the payload wholesale. The remedy binds a source-authentication key to the destination layer: the source's identity public key, published in the gateway directory, with a MAC or a signature over the descriptor that the destination verifies against a key it trusts.                                                                              | **The verification key**, and **what the destination may accept when it has no prior relationship with the source** — RFC-0858 names that second question for its own review.                                                                                                                                                         | changes |
| F12  | The destination's recognition of a cover envelope. A cover envelope is, in this revision, an ordinary envelope on a cover route with no cover-specific field, so the destination cannot tell a cover envelope from a live one. Two mechanisms are possible: the destination is told which route ids are cover routes, or the destination simply delivers cover envelopes as if they were live messages.                                                                                                                                                       | **Which of the two** — RFC-0858 says "the choice changes the protocol's observable behaviour". The first tells the destination about the source's traffic volume and trades cover traffic's unlinkability against the destination's ability to discard covers; the second preserves unlinkability and costs the destination the work. | changes |
| F13  | A relay-enforced mission domain. Section 7's requirement that routes within one mission domain not be routable from another domain had no mechanism, and the `domain_key`, `min_trust_score`, `min_transport_diversity` and `cover_policy` fields of `OnionDomain` were consumed by nothing. If a relay is to refuse another domain's traffic, the envelope must carry something that identifies the domain — and a domain identifier on the wire is itself an unlinkability cost, because a relay that can read it can group a source's envelopes by domain. | **Whether a relay enforces the domain at all**, and if so what identifies the domain on the wire — and RFC-0858 says the trade-off "needs its own adversarial review and a wire-version bump".                                                                                                                                        | changes |

### Type Coverage

This mission adds no specification type. It changes types the accepted RFC already defines,
and each change lands in the RFC first.

| RFC item                                       | Carried by | Where the change lands                                                                       |
| ---------------------------------------------- | ---------- | -------------------------------------------------------------------------------------------- |
| Hop record — §2.7.2, 354 bytes                 | F9         | The hop record's field table, the outer header's length rule and the maximum-plaintext bound |
| Destination descriptor — §2.7.4                | F11        | The descriptor's format, and the source authentication the destination verifies              |
| A cover envelope's observable behaviour — §6.1 | F12        | The observable-behaviour rules, and what the destination does with a cover                   |
| Outer header — §2.7.1                          | F13        | The outer header's field table, and the domain identifier it would carry                     |
| The envelope's length rule — §2.7.1            | F10        | The length rule, and the bucket the payload is rounded up to                                 |
| The published test vectors — §Test Vectors     | all five   | Recomputed against the final wire format                                                     |

**Nothing is unaccounted for.** Each of RFC-0858's fifteen future-work items is carried by
exactly one of the three missions `0858c`, `0858d` and `0858e` (this one, plus the now-open
`0858d` and the deferred `0858e`), and none of the other ten is carried by this one.

## Acceptance criteria

### F9 — the hop agreement

- [ ] RFC-0858 has been amended to state **which** variant it adopts, and the amendment records
      the property the weaker variant buys: forward secrecy **up to the relay's next epoch
      rotation**, not beyond it.
- [ ] The hop record carries the relay's ephemeral public key, and the hop record's field table,
      the outer header's length rule and the maximum-plaintext bound are **all three** recomputed
      with it. A field added to the hop record without the other two recomputed is not done.
- [ ] The relay's long-term key **authenticates** the relay's ephemeral and does **not** contribute
      to the shared secret, as the RFC states.
- [ ] The published test vectors are recomputed and re-published against the new preimage.
- [ ] The wire version is bumped, and §Compatibility records the migration from `0x0105`.

### F10 — the envelope length

- [ ] RFC-0858 has been amended to state the **bucket** the payload is rounded up to, and where
      the padding lives — inside the encrypted descriptor.
- [ ] The envelope's **public** length no longer reveals the payload length.
- [ ] The bandwidth cost the RFC names is stated, so an operator can size against it.
- [ ] The vectors are recomputed, and the wire version is bumped with the migration recorded.

### F11 — the destination layer's source authentication

- [ ] RFC-0858 has been amended to state the source-authentication key and how the destination
      verifies the descriptor against a key it trusts.
- [ ] The amendment states **what the destination may accept when it has no prior relationship
      with the source**, which RFC-0858 names for its own review. A destination that accepts any
      key it is handed has not solved the substitution problem.
- [ ] Section 3.3's security table states the authenticity the destination layer now has, in the
      same terms as the confidentiality it already has.
- [ ] The descriptor's format, the vectors and the wire version follow the change.

### F12 — the destination's recognition of a cover envelope

- [ ] RFC-0858 has been amended to **choose** between the two mechanisms, and the amendment
      states what the choice costs: either the destination learns the source's traffic volume, or
      the destination spends the work on covers.
- [ ] The observable behaviour is stated in terms an implementation can follow without reading
      the reasoning.
- [ ] The wire version is bumped, and §Compatibility records the migration.

### F13 — the relay-enforced mission domain

- [ ] RFC-0858 has been amended to state **whether a relay enforces the domain**, and if it does,
      what identifies the domain on the wire.
- [ ] The amendment states the **unlinkability cost** RFC-0858 names: a relay that can read the
      domain identifier can group a source's envelopes by domain.
- [ ] The thresholds the `OnionDomain` carries — `domain_key`, `min_trust_score`,
      `min_transport_diversity` and `cover_policy` — are each **consumed by something**, or the
      field is removed. A field that nothing reads is the defect F13 exists to close.
- [ ] The wire version is bumped, and §Compatibility records the migration.

### The tranche

- [ ] Each of the five items has been through **its own adversarial review**, under
      `docs/BLUEPRINT.md` §RFC Process, and the review record names the item it reviewed.
- [ ] Every published test vector is recomputed against the final wire format, and the vector
      suite is executable against it.
- [ ] The wire version is bumped **once** for the tranche if the five land together, and the
      §Compatibility entry states which items it covers.

## Implementation Guide

`docs/07-developers/networking-implementation-guide.md` — the companion guide. **The RFC's own
text is the authority on the rules**, and where the two differ, the RFC wins. The guide was
corrected in RFC-0858's round 94, which found that its Rust example did not compile and was
weaker than the shipped code.

The code these items would land in:

- `crates/octo-network/src/orr/types.rs` — the hop record, the outer header, the destination
  descriptor
- `crates/octo-network/src/orr/session.rs` — the hop agreement, the KDF family, the nonce
- `crates/octo-network/src/orr/onion.rs` — the construction and the peeling
- `crates/octo-network/src/orr/error.rs` — the error variants and the reason names
- `crates/octo-network/src/orr/route.rs` — the transport vector and the route construction

**None of this may be started before the RFC specifies the item it carries.** Mission `0858b`
holds the shipped code's defects and is the predecessor: this mission's work is an amendment to
the protocol `0858b` implements.

## Out of scope

- **F1 through F8 and F14 through F15** are carried by missions `0858e` and `0858d`. This
  mission does not touch them.
- **The shipped code's defects.** Those are carried by mission `0858b`, which is the
  predecessor: this mission's work is an amendment to the protocol `0858b` implements, so it
  starts after `0858b` lands.
- **Choosing between the options the RFC leaves open.** That choice is the RFC review's.

## Claimant

_Unclaimed — this mission is deferred._

## Pull Request

_None — this mission is deferred._

## Notes

- **The wire version is `0x0105`** and has been since v1.4.4. Every revision from v1.4.4 onward
  is a rule change on that version byte. **These five items are the first that would move it.**
- **The RFC's own §Future Work is the authority on each item**, and this record does not restate
  it beyond what the table above needs to be actionable.

# Mission: 0858 E0, the Replay-Eviction Residual and Its Missing Error Variant

> Since RFC-0858 v1.98.0 removed the high-water mark, a relay's replay cache
> is its **entire** replay defence. The hop MAC key derives from a cleartext,
> attacker-supplied `ephemeral_public_key`, so an outsider's layer verifies
> and opens exactly like a genuine one — which means an outsider can mint
> distinct route ids until a legitimate entry is evicted, and a captured
> genuine envelope then replays. Two candidate mechanisms were measured and
> **both fail**. A design study offers four options, recommends one that
> "strictly dominates" today's behaviour at zero cost, **and states plainly
> that nothing in it closes the residual**. What is owed is a decision, and an
> error variant that names the loss.

## Status

Open

## RFC

RFC-0858 (Networking): Onion Relay Routing — **§10.2** (replay state),
**§What This Protocol Does Not Do item 13**, **§Future Work F18**, **§2.4**
(the normative `OrrError` enum) and **§Mark Poisoning**.

## Dependencies

Gates the relay's inbound half. The plan records: "**E1a — the relay's
inbound half**: peel, replay-state ownership, relay key store … **Gated on
E0 (F18)** and E3 (F19)"
(`docs/plans/2026-12-06-the-node-path-the-spend-ledger-and-the-onion-route-v3.md:544-546`).

## Summary

### The cache is the whole defence

RFC-0858 v1.98.0 removed the relay's high-water mark:

> **F16 is closed by removal rather than built**, and no wire amendment or
> version byte is needed. The residual is item 13 — a captured genuine
> envelope replaying after cache eviction, needing both a capture and
> eviction pressure against a 65536-entry cache
>
> `rfcs/accepted/networking/0858-onion-relay-routing.md:97-99`

and RFC-0858's own summary states the consequence:

> With no mark there is nothing to poison. **Replay protection is the replay
> cache alone**, keyed by `replay_key(route_id, message_id, hop_index)` and
> checked before any decryption.
>
> `rfcs/accepted/networking/0858-onion-relay-routing.md:93-95`

Both facts verified in the tree:

- `MAX_REPLAY_CACHE_ENTRIES: usize = 65536`
  (`crates/octo-network/src/orr/session.rs:550`), applied at
  `session.rs:705-709`.
- `pub fn replay_key(route_id: &[u8; 32], message_id: &[u8; 32], hop_index: u16) -> [u8; 32]`
  (`session.rs:356-364`) — a BLAKE3 over the label, `route_id`, `message_id`
  and `hop_index`. A duplicate definition exists at
  `crates/octo-network/src/orr/cover_traffic.rs:287`.

Eviction is **insertion order, oldest first**: `evict_by_age` returns
immediately because `marks` is never populated —
"With the high-water mark removed, `marks` is never populated, so no entry
can ever age out and this pass would drain and rebuild the whole cache to
evict nothing" (`session.rs:745-750`) — leaving `evict_oldest` as the only
live policy. RFC-0858 says the same: "replay-cache eviction is **insertion
order, oldest first**" (`0858:3922-3923`).

### An outsider can mint a verifying layer

The hop MAC key is derived from a shared secret computed against a
**cleartext, attacker-supplied** key:

```rust
let shared_secret = Zeroizing::new(x25519_agree(
    relay_static_private,
    &record.ephemeral_public_key,
));
```

`crates/octo-network/src/orr/onion.rs:766-768`, feeding
`session::hop_session_key` (`:773-782`) and then `session::mac_key`
(`:801-812`, defined at `session.rs:242-259`). The relay's static **public**
key is public, so anyone can perform the same agreement. RFC-0858 states the
consequence:

> An outsider who can mint a verifying layer — still true, because the hop
> MAC key derives from a cleartext attacker-supplied `ephemeral_public_key` —
> can mint distinct route ids until the cache evicts a legitimate entry, and a
> captured genuine envelope then replays.
>
> `rfcs/accepted/networking/0858-onion-relay-routing.md:15022-15027`

`route_id` is attacker-chosen and `route_nonce` is public, so the number of
distinct route ids an outsider can mint is unbounded. **This is item 13, and
RFC-0858 now calls it the protocol's primary residual replay concern** —
"**v1.98.0 removed the high-water mark, so this item's shape changed and its
importance rose**" (`0858:15018-15019`).

### Both candidate mechanisms were measured, and both fail

> **Execution finding (2026-12-07): E0 is blocked on an RFC decision, not on
> implementation.** Both candidate mechanisms named above were checked against
> the code and neither closes item 13:
>
> - **A per-route quota does not bound eviction pressure.** The attack mints
>   **distinct route ids**, and the number of routes an outsider can mint is
>   unbounded — `route_id` is attacker-chosen and `route_nonce` is public. A
>   quota of Q entries per route still lets an outsider with K routes occupy
>   K·Q slots. Bounding the _number of routes_ as well would reintroduce a
>   route table filled by outsider insertions, which is the poisonable
>   per-route state v1.98.0 removed by deleting the high-water mark.
> - **An eviction policy an outsider cannot drive is not achievable under
>   this threat model.** […] the hop MAC key derives from a **cleartext,
>   attacker-supplied** `ephemeral_public_key`, so an outsider's layer
>   verifies **and opens** and is indistinguishable from a genuine one at the
>   relay. No eviction policy can tell them apart, so no policy can be
>   outsider-proof.
>
> `docs/plans/2026-12-06-the-node-path-the-spend-ledger-and-the-onion-route-v3.md:572-588`

### The error variant that cannot be raised, and the one that does not exist

`OrrError::HighWaterStateLost { routes: usize }` exists
(`crates/octo-network/src/orr/error.rs:167`, reason name at `:308`, counted
at `:344`) and is in RFC-0858's normative enum (`0858:973`). RFC-0858 is
explicit that it **must not** be raised:

> `HighWaterStateLost` names **high-water** state, and v1.98.0 removed the
> only high-water state in the protocol, so the variant is unreachable by
> construction and cannot be raised. It is retained, not deleted. **A
> replacement signal is owed**: a relay that loses replay-cache entries an
> outsider should not have been able to displace needs an observable event,
> and no variant names that today. Raising one is part of this item.
>
> `rfcs/accepted/networking/0858-onion-relay-routing.md:15038-15045`

The reason-name registry says the same: "**Retained in the enum, not
deleted**, for the record of what v1.4.7 through v1.97.0 specified … a
non-zero count means an implementation still carries the removed store"
(`0858:4813`).

So the tree carries a variant that reports state that no longer exists, and
no variant that reports the state that does. **Adding one is an amendment to
an Accepted RFC's normative error enum, which is RFC-process work** — it also
touches the reason-name registry, which binds names to variants and has a
lint (`scripts/lint-orr-enum-reasons.py`, `0858:5289`).

### What the design study concludes

`docs/plans/orr-f18-age-floor-eviction-study.md` is a design study, not an
RFC amendment, and states so: "**Status:** design study, not an RFC amendment.
Nothing here has been applied to the tree" (`:3`).

It offers **four** candidates (`:382-450`) — C1 anonymous rate-limited
admission credential, C2 proof-of-work admission, C3 epoch-scoped replay
cache, C4 accept item 13 and make it legible — and recommends C3:

> **This is the recommended default**, because it is the only candidate that
> strictly dominates today's behaviour: it adds an attacker-independent bound
> on the replay window at zero cost in availability, zero new trust, zero wire
> change, and one function parameter.
>
> `docs/plans/orr-f18-age-floor-eviction-study.md:436-438`

and the recommended point is stated again at `:530-545`: "Against today's
behaviour this default **strictly dominates**: it adds an attacker-independent
bound on the replay window (R3) at zero cost in availability (R2), zero new
trust (R8), zero wire change, and one function parameter".

**And it says plainly that none of it closes the residual:**

> **Item 13 is not closed by anything in this study, and nothing here claims
> it is.** The residual is unchanged in kind. What changes is that the
> residual can be _stated quantitatively_ and the policy around it
> _parametrized_ instead of left implicit.
>
> `docs/plans/orr-f18-age-floor-eviction-study.md:54-56`

> ### 7.1 Item 13 is not closed
>
> Nothing here closes item 13. A captured genuine envelope still replays once
> its entry is displaced, and no eviction policy can prevent that while a
> forged layer is indistinguishable from a genuine one.
>
> `docs/plans/orr-f18-age-floor-eviction-study.md:551-557`

**The fourth option is one the main plan never names.** C4 is:

> ### 5.4 C4 — accept item 13, and make it legible
>
> **Mechanism.** Today's policy, plus the eviction counter that already
> exists, plus the corrections in §2. […] **This is a legitimate choice**, and
> the study should say so rather than treat it as a failure. What is not
> legitimate is holding C4 while believing the replay window is bounded.
>
> `docs/plans/orr-f18-age-floor-eviction-study.md:440-450`

A search of the main plan for `legible`, `C4`, `epoch-scoped` and `age floor`
returns no such option: the main plan's E0 names only the two mechanisms that
fail (`plan:562-588`).

### The study's own blocker on its recommended default

The recommended default is `bucket_unit = epoch` (`study:533`), and the study
records that its implementability is unconfirmed:

> **Whether a relay can obtain the network's current epoch in this tree** is
> unverified beyond the precedent of `RouteRotator::should_rotate(current_epoch)`
> taking it as a caller parameter. […] whether the _relay_ half of a node has
> it at admission time has not been traced. **C3's implementability rests on
> this**, and it should be confirmed before the epoch knob is specified.
>
> `docs/plans/orr-f18-age-floor-eviction-study.md:595-600`

RFC-0850 states the other half: its section is headed "**R-Epoch: this RFC
does not specify the overlay epoch's producer**"
(`rfcs/accepted/networking/0850-deterministic-overlay-transport.md:1691`),
and its v1.9.0 row records that "nothing in this tree emits a finalized
height, so a height-derived source refuses exactly as a time-derived one
does" (`0850:1658`). **The epoch-scoped default is specifiable; it is not
buildable while nothing produces the epoch.**

### C1 couples E0 to the nullifier-scope decision

> **Mechanism.** A source obtains a batch of unlinkable credentials from an
> issuer. Each envelope carries one credential plus a nullifier that can be
> spent once. The relay verifies the credential and records the nullifier
> **in the same cache**.
>
> `docs/plans/orr-f18-age-floor-eviction-study.md:384-387`

The study calls C1 "the only candidate that closes item 13's displacement
half" and "the most expensive, and it is a protocol change rather than a
policy change. It is correctly filed as future work, not as a fix for F18"
(`:404-406`). Because the nullifier is recorded **in the replay cache**, its
scope — per route, per epoch, per network — is a decision E0 cannot make in
isolation.

### Two operator-facing defects the study measured

Recorded because they are the highest-value work in the study and are
independent of the E0 decision: the relay's replay state measures **8.609 MiB**
at its own bound against a published **2 MiB** (4.30×), the destination's set
measures **11.109 MiB** against a published 4 MiB (2.78×), and `evict_oldest`
performs a 65536-entry scan on every accepted envelope once the cache is full
— **151.9 µs**, "a hard ceiling of **6582 accepted envelopes per second per
core**, driven by an attacker who holds no secret"
(`study:46-52`, `:639-642`).

## Acceptance Criteria

- [ ] **The residual is either closed or explicitly accepted and made
      legible.** RFC-0858 states the current position as unresolved: item 13
      stands and F18 tracks it. A decision that leaves both in place while
      shipping a relay inbound half is not a decision.
- [ ] If the residual is **accepted**, an `OrrError` variant names it,
      **through the RFC process**. Adding a variant to an Accepted RFC's
      normative enum (`0858:973`) also binds it to the reason-name registry
      (`0858:4813`, lint at `0858:5289`), so this is an amendment, not a
      code change.
- [ ] `HighWaterStateLost` is **not** repurposed. RFC-0858 states it "is
      unreachable by construction and cannot be raised. It is retained, not
      deleted" (`0858:15038-15042`), and the registry records that a non-zero
      count "means an implementation still carries the removed store"
      (`0858:4813`). A variant naming replay-cache loss is a **new** variant.
- [ ] The decision **records that the epoch-scoped default is specifiable but
      not buildable** while nothing produces an RFC-0850 epoch — RFC-0850
      "does not specify the overlay epoch's producer" (`0850:1691`) and no
      source in the tree emits a finalized height (`0850:1658`), while the
      study's own §8 leaves it "unverified" whether a relay has the epoch at
      admission time (`study:595-600`).
- [ ] If C1 is chosen, the **nullifier's scope** is decided in the same
      change, because the relay "records the nullifier **in the same cache**"
      (`study:386`).
- [ ] The decision states the **measured quantitative residual** rather than
      asserting it. The study's framing is that the residual "can be _stated
      quantitatively_ and the policy around it _parametrized_"
      (`study:55-56`, `:551-557`).
- [ ] The two operator-facing defects — the 4.30× and 2.78× memory
      accounting errors and the 151.9 µs / 6582-per-second `evict_oldest`
      ceiling (`study:46-52`) — are filed or fixed. They are independent of
      every decision here and are the study's highest value per unit of work
      (`study:559-565`).
- [ ] The claim "no eviction policy can distinguish an outsider's layer from
      a genuine one" is **restated with its reason attached**, not as a bare
      impossibility: the hop MAC key derives from a cleartext,
      attacker-supplied `ephemeral_public_key` (`onion.rs:766-768`), so an
      outsider's layer verifies and opens identically.

## Must Not Happen

- **Do not implement an age floor and call F18 resolved.** The study is
  explicit: "**Do not implement an age floor and call F18 resolved.** It
  bounds exposure; it does not raise attacker cost" (`study:578-579`), and
  "The age floor does not raise the attacker's cost. **It lowers it**"
  (`study:30`).
- **Do not reintroduce per-route state of any kind** — no per-route
  counters, no per-route quotas, no per-route marks. The study's invariant
  I3 (`study:497-498`) and the plan's finding agree: bounding the route count
  "would reintroduce a route table filled by outsider insertions, which is
  the poisonable per-route state v1.98.0 removed"
  (`plan:580-582`).
- **Do not make `overflow = refuse` reachable by default**, or a
  public-key holder acquires a total availability attack (`study:489-494`,
  `:580-581`).
- **Do not raise `HighWaterStateLost`.** It names state v1.98.0 removed, and
  a non-zero count would read as an implementation that still carries the
  removed store (`0858:4813`).
- **Do not wire a relay inbound half before this is decided.** RFC-0858's
  own sequencing note: "This is latent while no relay path exists … It
  becomes live the moment a relay inbound half is wired, so it belongs in
  scope **before** any such work lands" (`0858:15046-15049`).
- **Do not treat the design study as an amendment.** It says so on its first
  line (`study:3`), and its recommended default rests on an epoch the tree
  does not produce.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Why this is a decision and not an implementation

The plan's execution finding is the load-bearing sentence: "**E0 is blocked
on an RFC decision, not on implementation**" (`plan:572`). The two mechanisms
the plan proposed are both impossible under the threat model, the study's
recommended default is unbuildable until something produces an epoch, and the
study's fourth option — accept the residual and make it legible — is the only
one that is available today and is not named in the main plan at all.

### The two documents disagree about the per-route quota

The main plan's E0 asks for "a per-route quota an unauthenticated envelope
cannot consume, or an eviction policy that cannot be driven by an outsider"
(`plan:562-564`), then records that both fail (`plan:572-588`). The study
goes further and lists the per-route quota among "Candidates that look like
solutions and are not": "The attacker mints **distinct** route ids, so a
per-route cap never binds. Bounding the route _count_ reintroduces
attacker-controlled per-route state — R4. **Already withdrawn, and correctly
so**" (`study:456`). Any decision should cite the study's version, which
names the invariant.

### Both plan documents are gitignored

`docs/plans/` is excluded by `.gitignore:50`. Both
`2026-12-06-the-node-path-the-spend-ledger-and-the-onion-route-v3.md` and
`orr-f18-age-floor-eviction-study.md` are present in the working tree and
absent from history. The study's own grounding line records the revision it
was measured at — "`next` @ `435de64f`, working tree clean" (`study:10`) —
which is **not** the current `HEAD` (`2be618a4d`). Its measurements are
reproduced here as the study's figures; the code claims it rests on
(`MAX_REPLAY_CACHE_ENTRIES`, `replay_key`, the `x25519_agree` site, the empty
`marks` early return) were re-read at `2be618a4d` and still hold.

### Verified

Read against the tree at `2be618a4d` on `next`: `MAX_REPLAY_CACHE_ENTRIES`
and its two enforcement sites; `replay_key` in `session.rs` and its duplicate
in `cover_traffic.rs`; the empty-`marks` early return in `evict_by_age`;
`OrrError::HighWaterStateLost` and its reason-name and counter arms; the
`x25519_agree` site and the `mac_key` derivation chain; RFC-0858's v1.98.0
summary, F18 section, §10.2 eviction rule, item-13 references, normative enum
entry, reason-name registry row and round-97 lint note; RFC-0850's R-Epoch
heading and v1.9.0 row; the main plan's E0 and execution-finding passages;
and the study's executive summary, C1–C4, recommended default, §7.1, §7.3,
§8 and Appendix B.

**Not verified:** the study's measurements (8.609 MiB, 11.109 MiB, 151.9 µs,
6582/s). They were taken with throwaway probes at `435de64f`
(`study:10`, `:634-642`) and are reproduced as the study's figures. The
attacker's mint cost is also unmeasured — the study says so: "**The
attacker's mint cost is unmeasured** … it is `null`, not an estimate"
(`study:592-594`).

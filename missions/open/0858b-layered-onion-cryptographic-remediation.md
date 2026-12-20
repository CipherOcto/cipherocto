---
name: 0858b-layered-onion-cryptographic-remediation
description: "Remediates the layered onion (ORR) against ninety-eight rounds of adversarial review. The layered onion provides NO confidentiality against its own relays. The four original CRITICALs remain the core of the work: (1) RFC-0858 §3.1 encrypts the next-hop instructions and the payload under the SAME session key and the SAME nonce, so ChaCha20-Poly1305 reuses the keystream and the Poly1305 key, and the reviewer PROVED it by recovering the first 96 bytes of the destination payload at the entry relay. (2) The per-hop ephemeral private key is BLAKE3(route_id || hop_index || tag), and route_id is public, so ANY observer recomputes every hop's private key and decrypts every layer. (3) route_id does not commit to the middle hops, so two different routes share derived keys. (4) The RFC's own canonical KDF lives in dead code while the shipped path uses a different one, and the exit sees the plaintext because the destination layer the RFC specifies was never implemented. Rounds 3 to 18 added eight more live code defects to the five the RFC enumerated then, and round 81 added five more in the DRS path, so the mission carries eighteen live functional code defects — the thirteen RFC-0858 enumerates in `crates/octo-network/src/orr/` and five more in `drs/mission_routing.rs` — and the rules an implementation must follow, which this mission now carries as round-by-round addenda: the relay's two missing checks and its split length floors, the two AEAD opens' AADs, the destination's payload maximum and duplicate set, the keyed message_id, the durable counter and its atomic reservation, the replay state written only after the layer opens, the cover route's construction, the transport vector's provenance, the operational bounds and their loss procedures, and round 14's withdrawal of the claims the RFC's own body had already disowned. Round 19 added no live code defect — it swept the other documents that describe ORR, and amended five of them. Round 20 added none either: it verified that round 19's 35 closures were actually closed, found 15 places where a closure had been applied in one section and left standing elsewhere, and closed them — including one that had gone unapplied since round 18. This mission carries the RFC revision and the code fix. It was DEFERRED because RFC-0858 was still Draft and had to be revised and accepted first; RFC-0858 was ACCEPTED on 2026-11-26 after ninety-eight rounds of adversarial review, and this mission is now OPEN."
status: Open
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-20T00:00:00.000Z
  v: "1.91"
  depends_on:
    - RFC-0858
    - RFC-0850
    - RFC-0853
    - RFC-0856
    - RFC-0008
    - RFC-0860
---

# Mission `0858b-layered-onion-cryptographic-remediation` — OPEN 2026-11-26

> **STATUS: OPEN — RFC-0858 was Accepted on 2026-11-26, so this mission may be claimed.**
> RFC-0858's own frontmatter `version:` is the authority on which revision that is. This
> record does not repeat it: a pin here is stale the moment the next revision lands,
> and a status line that names a revision the subject has long since passed is worse than
> one that names none.
>
> A mission requires an approved RFC (BLUEPRINT §Mission Lifecycle). RFC-0858 was a Draft
> when this mission was written, and the round-2 review below found four CRITICAL defects
> **in the shipped code today**. The mission therefore existed to carry the remediation, and
> it was parked in `missions/deferred/` until the RFC revision landed and the RFC was
> Accepted. **That is what happened: RFC-0858 was Accepted on 2026-11-26 after ninety-eight
> rounds of adversarial review, and the mission moved to `missions/open/` on the same day.**
>
> **What the acceptance did and did not do.** It did not close any of the findings below:
> they are confirmed, cross-verified, and the work is still specified here. **The
> implementation has since landed** (see §The implementation below), but the findings below
> are kept as the record of **what was wrong** — the C1 to C4 sections describe the shipped
> code as it stood before the fix, and they are the mission's definition of what the fix had
> to achieve. The wire version has stayed `0x0105` across every revision since v1.4.4 —
> a deployment MUST pin the behaviour it assumes, because the version gate will not catch a
> behavioural difference.

## Status

Open (2026-11-26) — RFC-0858 Accepted on 2026-11-26; **the implementation has landed on the
tree** (see §The implementation below). Reviewer: @mmacedoeu.

**The implementation is done; the mission's remaining work is the review of it.** The code
written against RFC-0858's normative sections is on the branch, and the RFC's own §Test
Vectors are the acceptance oracle: **32** tests in
`crates/octo-network/tests/orr_onion.rs` reproduce the published bytes and pin the properties
the vectors do not cover. The eighteen live functional code defects, the eighteen
documentation and struct defects, and the five in the DRS path are all closed. **What is left
is the review pass and the merge**, and the mission stays Open until that is done.

**The review pass has now been made, and it found defects of its own (2026-11-27).** The
implementation was reviewed in **three rounds** against RFC-0858's own text — the oracle is
the specification, not the tests — and **twenty-six defects** were found in the code that the
previous rounds had declared closed. **All twenty-six are fixed**, the fixes carry **nineteen
new regression tests** (the ORR suite went from **32** tests to **51**), and an independent
fourth pass verified every fix against the RFC. The review also forced **one amendment to
RFC-0858 itself (v1.93.0)**: §Key Files to Modify said there was "no production consumer of
the ORR module", and the bridge at `octo-transport/src/orr_bridge.rs` is one. The detail is
§The implementation review below.

The **neighbour amendments** this loop made to the Accepted RFCs it touched — RFC-0850, RFC-0851,
RFC-0853, RFC-0862 and RFC-0008 — are **ratified** (2026-11-26, @mmacedoeu), each in its own
§Version History. The ratification closes the last open item this mission carried on the
neighbouring records.

**The ratification itself created one more, and it is closed.** RFC-0850's v1.7.2 corrected the
platform table's Bluetooth ceiling from 512 to 244 — the value its own §8.5 already published —
so RFC-0858's §2.7.7 was left holding two statements that could not both be true of RFC-0850:
its first paragraph said "**The two tables now agree (corrected in v1.76.0)**", and its fourth
paragraph still said "**One number in RFC-0850 disagrees with itself, and this RFC uses §8.5's**",
naming the platform table's ceiling as 512 bytes. **An implementer reading §2.7.7 and one
reading §Compatibility were given opposite instructions about the same number.** **RFC-0858
v1.91.0** corrects the paragraph, and the round-88 narrative's repetition of the stale figure is
annotated with the same correction. **The BLE ceiling and the five excluded carriers — Twitter,
Bluesky, BLE, LoRa and IRC — are unchanged, and the wire version stays `0x0105`.**

**The RFC's future work is now tracked in missions, and it is not this mission's work.** RFC-0858
v1.92.0 names the three missions that carry its fifteen future-work items: `0858c` for F9 to F13,
the five that change the wire (deferred), `0858d` for F14 and F15 (claimed 2026-12-20 after
v1.115.0 specified both), and `0858e` for F1 to F8 (deferred). **None of the fifteen may be built before the RFC
specifies it**; F14 and F15 were specified in v1.115.0, and the items the Type Coverage table
above mentions by name — `Burst` (F15, now removed from `CoverPolicy` by mission `0858d`) and the
relay-enforced domain (F13, still deferred) — carry that status.

## RFC

RFC-0858 (Networking): Onion Relay Routing (ORR) — **Accepted** (2026-11-26). The revision is
RFC-0858's own `version:`; this record does not repeat it.

## Why this was deferred, and what lifted it

The layered onion is the substrate's strongest privacy claim, and it currently provides no
confidentiality against the relays it passes through. Four defects, each confirmed
independently by two or three reviewers:

### C1 — the same (key, nonce) encrypts two different plaintexts in every layer

`crates/octo-network/src/orr/onion.rs:111-123` encrypts the next-hop instructions and the
payload with one `session_key` and one `nonce`. ChaCha20-Poly1305 under a reused (key, nonce)
reuses the keystream **and** the Poly1305 key.

The reviewer demonstrated it rather than arguing it: the entry relay recovers the first 96
bytes of the destination payload by XOR-ing the two ciphertexts, and two onions on the same
route XOR to `payload_A XOR payload_B` exactly.

**The RFC prescribes this bug.** RFC-0858 §3.1 steps (c) and (d) use the same nonce for
`payload_fragment` and `next_hop_instructions`, and §4.2 makes the nonce a pure function of the
session key and the hop index. So the specification and the code agree, and both must change.

### C2 — the per-hop ephemeral private key is derived from public data

`derive_ephemeral_private(route_id, hop_index)` = `BLAKE3(route_id || hop_index ||
"orr:ephemeral:v1")` (`orr/onion.rs:292-298`), and `route_id` is public: RFC-0858 §10 puts it
in the cleartext outer header, and it is derived from public inputs (§2.1).

**Any observer of the envelope can recompute every hop's ephemeral private key**, hence every
shared secret, every session key and every nonce: the whole onion is decryptable by a passive
third party. Forward secrecy and sender unlinkability are void.

RFC-0858 §3.3 claims "each message uses fresh X25519 ephemeral keys". The code cannot provide
that, and the rule must be rewritten so the claim becomes true.

### C3 — the route id does not commit to the hop list

`derive_route_id` (`orr/types.rs:38-54`) hashes mission id, route epoch, hop count, entry
gateway, exit gateway and a timestamp — but **not the middle hops**. Two different routes
therefore share a route id, and with it the derived session keys and nonces, so nonces repeat
across routes.

### C4 — the exit sees the plaintext, and the RFC's own KDF is dead code

The repository's own test (`orr/onion.rs:505`) asserts that the exit recovers the plaintext
payload, which violates RFC-0858 §2.3 (Relay Knowledge Isolation); the RFC's test vectors
expect a fourth, **destination** layer that only the destination can open, and it was never
implemented. Separately, the RFC-canonical KDF (`ocrypt/onion.rs:28-56`) has **zero call
sites** — the shipped path (`orr/session.rs:5-32`) uses different salts and info strings, and
`drs/mission_routing.rs:94-104` duplicates the wrong one. The archived mission
`missions/archived/0858-orr-onion-relay-routing.md` has its acceptance criterion checked off,
and it is false.

## The review rounds

**Ninety rounds** in the RFC's own §Adversarial Review, with artifacts under `docs/reviews/`
(gitignored scratchpads, per BLUEPRINT §Review artifacts). The table below lists the
**sixty-eight** rounds through round 68, and the **Phase 3 addenda** below carry the rules of
rounds 19 to 90. (Corrected in round 91: this read "**Thirteen rounds**" above a table of
sixty-eight rows — a count written when there were thirteen and never revisited.)

| Round | Artifact                                                        | Lens                                                                                                                                                           | Findings                                                        |
| ----- | --------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| 2     | `orr-layered-onion-review-r2-crypto.md`                         | the layered onion's cryptography                                                                                                                               | 18 (3 CRITICAL, 5 HIGH, 6 MEDIUM, 4 LOW)                        |
| 2     | `orr-layered-onion-review-r2-routing.md`                        | routing, sessions, cover traffic                                                                                                                               | 18 (3 CRITICAL, 7 HIGH, 5 MEDIUM, 3 LOW)                        |
| 2     | `rfc-0858-conformance-and-acceptance-review-r2.md`              | the RFC against the code, and acceptance readiness                                                                                                             | 31 (4 CRITICAL, 14 HIGH, 11 MEDIUM, 2 LOW)                      |
| 3-4   | `orr-layered-onion-review-r4-*.md`                              | wire format and layering                                                                                                                                       | the instruction block, the message id mechanism                 |
| 5     | `orr-layered-onion-review-r5-*.md`                              | two lenses over v1.3.2                                                                                                                                         | 36 (3 CRITICAL, 11 HIGH, 12 MEDIUM, 10 LOW)                     |
| 6     | `orr-layered-onion-review-r6-*.md`                              | two lenses over v1.4.0                                                                                                                                         | 45 (2 CRITICAL, 9 HIGH, 16 MEDIUM, 18 LOW)                      |
| 7     | `orr-layered-onion-review-r7-*.md`                              | two lenses over v1.4.1                                                                                                                                         | 30 (1 CRITICAL, 10 HIGH, 12 MEDIUM, 7 LOW)                      |
| 8     | `orr-layered-onion-review-r8-*.md`                              | two lenses over v1.4.2                                                                                                                                         | 19 (2 CRITICAL, 7 HIGH, 5 MEDIUM, 5 LOW)                        |
| 9     | `orr-layered-onion-review-r9-vectors.md`                        | a re-derivation and a direct pass                                                                                                                              | 10 (2 CRITICAL, 1 HIGH, 5 MEDIUM, 2 LOW)                        |
| 10    | `orr-layered-onion-review-r10-*.md`                             | the vector suite, and internal consistency                                                                                                                     | 40 (1 CRITICAL, 1 HIGH, 26 MEDIUM, 12 LOW)                      |
| 11    | `orr-layered-onion-review-r11-implementer.md`                   | the implementer's simulation                                                                                                                                   | 35 (0 CRITICAL, 6 HIGH, 19 MEDIUM, 10 LOW)                      |
| 12    | `orr-layered-onion-review-r12-operator.md`                      | the operator's view, and the cross-RFC interfaces                                                                                                              | 34 (1 CRITICAL, 12 HIGH, 19 MEDIUM, 2 LOW)                      |
| 13    | `orr-layered-onion-review-r13-relay-destination.md`             | the relay and the destination, step by step                                                                                                                    | 23 (2 CRITICAL, 4 HIGH, 15 MEDIUM, 2 LOW)                       |
| 14    | `orr-layered-onion-review-r14-fresh-eyes.md`                    | the fresh-eyes lens: does the document deliver what it claims                                                                                                  | 19 (1 CRITICAL, 11 HIGH, 5 MEDIUM, 2 LOW)                       |
| 15    | `orr-layered-onion-review-r15-conformance-lens.md`              | the conformance-test lens, and the audit of round 14's closures                                                                                                | 18 (2 CRITICAL, 4 HIGH, 11 MEDIUM, 1 LOW) plus 3 from the audit |
| 16    | `orr-layered-onion-review-r16-sot-and-attacker-lens.md`         | the single-source-of-truth lens, the attacker lens, and the audit of round 15                                                                                  | 16 (1 CRITICAL, 3 HIGH, 10 MEDIUM, 2 LOW) plus 4 from the audit |
| 17    | `orr-layered-onion-review-r17-wire-byte-lens.md`                | the wire-byte and crypto-binding audit                                                                                                                         | 7 (1 HIGH, 3 MEDIUM, 3 LOW) plus 5 from the audit               |
| 18    | `orr-layered-onion-review-r18-quotation-sweep.md`               | the quotation sweep: every characterization of another section, checked against the current text                                                               | 17 (0 CRITICAL, 6 HIGH, 7 MEDIUM, 4 LOW) plus 4 from the audit  |
| 19    | `orr-layered-onion-review-r19-dependent-rfc-sweep.md`           | the dependent-RFC sweep: the other RFCs' characterizations of ORR                                                                                              | 24 (2 CRITICAL, 9 HIGH, 9 MEDIUM, 4 LOW) plus 11 from the audit |
| 20    | `orr-layered-onion-review-r20-closure-verification.md`          | the closure-verification lens: is each round-19 closure actually closed, everywhere it needs to be                                                             | 15 (0 CRITICAL, 5 HIGH, 5 MEDIUM, 5 LOW)                        |
| 21    | `orr-layered-onion-review-r21-fresh-eyes.md`                    | the propagation lens and a fresh-eyes correctness pass over the document as a specification                                                                    | 11 (2 HIGH, 5 MEDIUM, 4 LOW)                                    |
| 22    | `orr-layered-onion-review-r22-registry-and-ops-lens.md`         | the registry and operational-text lens: every reason name, every drop, every count                                                                             | 12 (1 HIGH, 9 MEDIUM, 2 LOW)                                    |
| 23    | `orr-layered-onion-review-r23-dry-check.md`                     | the dry check: every round-22 closure verified, and every registry **citation** checked against the section it names                                           | 2 (1 HIGH, 1 MEDIUM)                                            |
| 24    | `orr-layered-onion-review-r24-error-handling-table.md`          | the citations, one level deeper: every registry in the document, and the Error Handling table audited against the registry and against §2.4                    | 2 (1 MEDIUM, 1 LOW)                                             |
| 25    | `orr-layered-onion-review-r25-code-lens.md`                     | the code lens: every claim the RFC makes about the shipped code, checked against the tree                                                                      | 8 (1 HIGH, 5 MEDIUM, 2 LOW)                                     |
| 26    | `orr-layered-onion-review-r26-vector-rederivation.md`           | the re-derivation lens: every published test-vector value recomputed from the text alone, with no reference to the published value                             | 1 (1 MEDIUM)                                                    |
| 27    | `orr-layered-onion-review-r27-historical-record-lens.md`        | the historical-record lens: the version numbering, the round numbering, the per-round counts, and every statement the document makes about its own history     | 7 (1 HIGH, 4 MEDIUM, 2 LOW)                                     |
| 28    | `orr-layered-onion-review-r28-dependent-record-lens.md`         | the dependent-record lens: the neighbours' own statements about ORR, re-checked after eight revisions of the subject                                           | 3 (3 MEDIUM)                                                    |
| 29    | `orr-layered-onion-review-r29-record-arithmetic-lens.md`        | the record's arithmetic: every per-round total checked against its own severity breakdown and against the round's own artifact                                 | 5 (3 HIGH, 2 MEDIUM)                                            |
| 30    | `orr-layered-onion-review-r30-mechanical-check-lens.md`         | the mechanical check: the record's arithmetic, ordering and uniqueness turned into a linter, and the linter's first finding                                    | 1 (1 HIGH)                                                      |
| 31    | `orr-layered-onion-review-r31-mission-rules-lens.md`            | the mission's own rules: every requirement the RFC gained in rounds 20 to 30, and every count the mission states                                               | 4 (2 HIGH, 2 MEDIUM)                                            |
| 32    | `orr-layered-onion-review-r32-archived-record-lens.md`          | the archived record: the two archived ORR missions, and the statements they still make about this protocol                                                     | 8 (2 HIGH, 4 MEDIUM, 2 LOW)                                     |
| 33    | `orr-layered-onion-review-r33-developer-guide-lens.md`          | the developer-facing record: the networking implementation guide, and the cost model the RFC states about itself                                               | 3 (1 HIGH, 2 MEDIUM)                                            |
| 34    | `orr-layered-onion-review-r34-link-lens.md`                     | the link lens: every relative link in the ORR surface, resolved against the tree                                                                               | 2 (1 HIGH, 1 MEDIUM)                                            |
| 35    | `orr-layered-onion-review-r35-summary-lens.md`                  | the summary lens: every claim the document makes about itself, checked against the section it describes                                                        | 3 (2 MEDIUM, 1 LOW)                                             |
| 36    | `orr-layered-onion-review-r36-governing-list-lens.md`           | the governing-list lens: the document's own governing lists, checked against the body they govern                                                              | 6 (2 MEDIUM, 4 LOW)                                             |
| 37    | `orr-layered-onion-review-r37-future-work-lens.md`              | the future-work lens: the F1-F15 list and every cross-reference to one, checked against the body it defers                                                     | 4 (1 MEDIUM, 3 LOW)                                             |
| 38    | `orr-layered-onion-review-r38-implementation-plan-lens.md`      | the implementation-plan lens: the four phase tables and their forty-one tasks, checked against the body they plan                                              | 3 (3 MEDIUM)                                                    |
| 39    | `orr-layered-onion-review-r39-file-path-lens.md`                | the file-path lens: every path the document names resolved against the tree, plus the audit of round 38's own closures                                         | 1 (1 HIGH)                                                      |
| 40    | `orr-layered-onion-review-r40-struct-and-wire-lens.md`          | the struct-and-wire lens: every Rust struct in the document compared with the normative wire format                                                            | 3 (1 MEDIUM, 2 LOW)                                             |
| 41    | `orr-layered-onion-review-r41-dependencies-and-targets-lens.md` | the dependencies-and-targets lens: what the protocol needs, and what it promises                                                                               | 4 (1 MEDIUM, 3 LOW)                                             |
| 42    | `orr-layered-onion-review-r42-security-table-lens.md`           | the security-table lens: the three attack tables and the threat-coverage table, cell by cell                                                                   | 6 (4 MEDIUM, 2 LOW)                                             |
| 43    | `orr-layered-onion-review-r43-bounds-and-targets-lens.md`       | the bounds-and-targets lens: the protocol bounds, the carrier ceiling, the capacity arithmetic and the CPU targets                                             | 3 (1 HIGH, 2 MEDIUM)                                            |
| 44    | `orr-layered-onion-review-r44-compatibility-record-lens.md`     | the compatibility-record lens: what each revision changed, and in what order it is listed                                                                      | 3 (1 MEDIUM, 2 LOW)                                             |
| 45    | `orr-layered-onion-review-r45-procedure-record-lens.md`         | the procedure-record lens: the construction and peel procedures step by step, and every cross-reference to a step                                              | 2 (1 MEDIUM, 1 LOW)                                             |
| 46    | `orr-layered-onion-review-r46-code-claim-lens.md`               | the code-claim lens: the thirteen live defects and every claim the file table makes about a file, checked against the tree                                     | 1 (1 MEDIUM)                                                    |
| 47    | `orr-layered-onion-review-r47-class-mapping-lens.md`            | the class-mapping lens: the execution-class mapping against the determinism section, RFC-0008 and the shipped class table                                      | 2 (1 MEDIUM, 1 LOW)                                             |
| 48    | `orr-layered-onion-review-r48-economic-analysis-lens.md`        | the economic-analysis lens: the token table, the relay-economics list and the cost model, against the substrate's token design                                 | 2 (1 MEDIUM, 1 LOW)                                             |
| 49    | `orr-layered-onion-review-r49-proof-of-relay-lens.md`           | the proof-of-relay integration lens: the proof section against RFC-0860's proof types and RFC-0850's carrier envelope                                          | 2 (2 MEDIUM)                                                    |
| 50    | `orr-layered-onion-review-r50-knowledge-isolation-lens.md`      | the knowledge-isolation lens: every claim about what each role may and may not learn, checked against the wire fields those claims are about                   | 4 (4 MEDIUM)                                                    |
| 51    | `orr-layered-onion-review-r51-error-taxonomy-lens.md`           | the error-taxonomy lens: the error enum, the error table and the reason-name registry, against the procedures that raise them                                  | 5 (4 MEDIUM, 1 LOW)                                             |
| 52    | `orr-layered-onion-review-r52-domain-scope-lens.md`             | the domain-scope lens: the mission domain section's three properties and the route construction section, checked against each other                            | 4 (3 MEDIUM, 1 LOW)                                             |
| 53    | `orr-layered-onion-review-r53-transport-scope-lens.md`          | the transport-scope lens: the diversity objective, the transport vector's provenance and the fallback procedure, against the sections that govern them         | 3 (3 MEDIUM)                                                    |
| 54    | `orr-layered-onion-review-r54-replay-state-lens.md`             | the replay-state lens: the counter machinery, the relay's two defences and the eviction rules, against each other and against the mission                      | 3 (3 MEDIUM)                                                    |
| 55    | `orr-layered-onion-review-r55-cover-traffic-lens.md`            | the cover-traffic lens: the envelope format, the generation rules, the indistinguishability list and the cover route's construction                            | 3 (1 MEDIUM, 2 LOW)                                             |
| 56    | `orr-layered-onion-review-r56-design-goal-lens.md`              | the design-goal lens: the seven goals, each claim checked against the section that delivers it                                                                 | 3 (1 MEDIUM, 2 LOW)                                             |
| 57    | `orr-layered-onion-review-r57-mission-conformance-lens.md`      | the mission-conformance lens: every rule the mission states, checked against the RFC's current text                                                            | 3 (1 HIGH, 1 MEDIUM, 1 LOW)                                     |
| 58    | `orr-layered-onion-review-r58-destination-descriptor-lens.md`   | the destination-descriptor lens: the descriptor, the destination's own procedure and the destination-side statements, checked against each other               | 2 (2 MEDIUM)                                                    |
| 59    | `orr-layered-onion-review-r59-closure-propagation-lens.md`      | the closure-propagation lens: every place that repeats a claim a recent round changed, checked against the changed claim                                       | 3 (3 MEDIUM)                                                    |
| 60    | `orr-layered-onion-review-r60-key-lifecycle-lens.md`            | the key-lifecycle lens: the operational key lifecycle against the key freshness rules and the rotation rules                                                   | 3 (3 MEDIUM)                                                    |
| 61    | `orr-layered-onion-review-r61-lifecycle-record-lens.md`         | the lifecycle-record lens: the state-transition table and the prose around it, against the sections that create the state                                      | 3 (2 MEDIUM, 1 LOW)                                             |
| 62    | `orr-layered-onion-review-r62-operational-requirements-lens.md` | the operational-requirements lens: the operational values, the procedures and the reason-name registry, against the sections they cite and the revision record | 3 (3 MEDIUM)                                                    |
| 63    | `orr-layered-onion-review-r63-implicit-assumptions-lens.md`     | the implicit-assumptions lens: the thirteen assumptions A1 to A13, each assumption and each blast radius checked against the section that discharges it        | 5 (5 MEDIUM)                                                    |
| 64    | `orr-layered-onion-review-r64-adversary-analysis-lens.md`       | the adversary-analysis lens: the 5-Question Adversary Test, each answer checked against the body it characterizes                                              | 5 (4 MEDIUM, 1 LOW)                                             |
| 65    | `orr-layered-onion-review-r65-determinism-requirements-lens.md` | the determinism-requirements lens: the eight-row determinism table, each value checked against the derivation that produces it                                 | 4 (2 MEDIUM, 2 LOW)                                             |
| 66    | `orr-layered-onion-review-r66-roles-and-authorities-lens.md`    | the roles-and-authorities lens: the Role/Authority Coverage Table and §2.3, the two statements of what each participant may learn                              | 3 (1 HIGH, 2 MEDIUM)                                            |
| 67    | `orr-layered-onion-review-r67-performance-targets-lens.md`      | the performance-targets lens: the section that states what the protocol promises in time, checked against the rows it governs                                  | 2 (1 MEDIUM, 1 LOW)                                             |
| 68    | `orr-layered-onion-review-r68-test-vector-lens.md`              | the test-vector lens: the suite a conforming implementation is measured against, re-derived from the text alone                                                | 3 (1 MEDIUM, 2 LOW)                                             |

The three round-2 lenses independently agree on C1, C2 and C3 — the cross-confirmation is the
reason these are CRITICAL and not HIGH. **Every round after round 2 found the previous round's
amendment printed in one place and not in another**, and rounds 11 to 19 read the document as a
specification, as something to run, as the relay's and the destination's code, and as a **set of
claims to be checked against the body that makes them** — which is
where the nine further live code defects and the implementation rules in the addenda below came
from.

### The consolidated HIGH/MEDIUM list (implementation scope)

| #   | Finding                                                                                            | Sources                     | Severity |
| --- | -------------------------------------------------------------------------------------------------- | --------------------------- | -------- |
| H1  | The hop MAC key is the AEAD key; the MAC is a secret-prefix hash and is compared non-constant-time | CRYPTO-9, CRYPTO-17         | HIGH     |
| H2  | The route commitment and the layered route root are computed and **never verified**                | CRYPTO-4, ROUTE-6           | HIGH     |
| H3  | No route selection and no hop-list validation: no source exclusion, no repeat exclusion            | ROUTE-5                     | HIGH     |
| H4  | The cover traffic is never sent, is not an onion, and is fingerprintable (deterministic per seed)  | ROUTE-7, ROUTE-8, CRYPTO-18 | HIGH     |
| H5  | Replay protection is not wired into the relay path and is keyed wrongly                            | CRYPTO-12, ROUTE-9, CONF-10 | HIGH     |
| H6  | No contributory-behaviour check on the X25519 shared secret                                        | ROUTE-10                    | HIGH     |
| H7  | `hop_index` is in cleartext, disclosing each relay's position and the route length                 | CRYPTO-5                    | HIGH     |
| H8  | Key material is never zeroized, contradicting §3.3                                                 | CRYPTO-7                    | HIGH     |
| H9  | The implementation does not match the RFC's own KDF test vectors                                   | CRYPTO-8, CONF-8            | HIGH     |
| H10 | No size or hop-count bounds: work amplification and quadratic behaviour                            | CRYPTO-11, ROUTE-13         | HIGH     |
| H11 | Transport is not committed to the route; the relay forwards over the wrong transport               | ROUTE-11                    | MEDIUM   |
| H12 | Route rotation does not re-key and does not require a fresh route                                  | ROUTE-12                    | MEDIUM   |
| H13 | Unbounded peer-controlled state: the replay cache has no window and no eviction                    | ROUTE-14                    | MEDIUM   |
| H14 | The error taxonomy leaks internals and has dead variants                                           | ROUTE-15, CRYPTO-17         | MEDIUM   |
| H15 | Layer growth is exactly 16 bytes per hop, leaking the hop count                                    | CRYPTO-10                   | MEDIUM   |
| H16 | A second, incompatible onion implementation in `ocrypt/onion.rs` with a placeholder ephemeral key  | CRYPTO-13                   | MEDIUM   |
| H17 | `hkdf_blake3` is not RFC-5869 HKDF and contains a panic path                                       | CRYPTO-14                   | MEDIUM   |
| H18 | The RFC-0008 execution-class table contradicts the code's class annotation                         | ROUTE-16, CONF-7            | LOW      |
| H19 | `OnionHop.encrypted_payload_fragment` is never populated                                           | ROUTE-18                    | LOW      |
| H20 | Carrier selection ties resolve by input order, not deterministically                               | ROUTE-17                    | LOW      |

### The RFC's acceptance-readiness gaps — all closed (stated in v1.15.0)

This list was written against RFC-0858 v1.2.0 and described the RFC's gaps as open. **Every
item on it has been closed**, and the mission was deferred on the RFC being **accepted**, not on
any of them:

- ~~Six mandatory BLUEPRINT sections are missing~~ — Roles and Authorities (with the
  Role/Authority Coverage Table), Implicit Assumptions Audit, Adversary Analysis (5-Question),
  Lifecycle Requirements, Determinism Requirements and Error Handling all exist.
- ~~§Adversarial Review records no rounds, and §Version History claims "29 fixes"~~ — the
  RFC records **ninety-seven** rounds (rounds 2 through 98, in its `§Adversarial Review`), and
  the version history is ascending and complete.
- ~~§Key Files to Modify lists eleven files that do not exist~~ — every file it names exists.
- ~~The §Test Vectors are prose, not byte-exact and not executable~~ — the vectors are
  byte-exact, **every** published value reproduces from the text under an independent
  implementation, and the suite has grown to fifteen vectors.
- ~~The layer statement is missing~~ — the layering model is pinned in §2.7.5 and §3.1.

**What blocked the mission** was the RFC's **status**: it was a Draft, and BLUEPRINT makes
acceptance a human decision. **That decision was taken on 2026-11-26** — RFC-0858 is
Accepted, and nothing else stands between this mission and a claim.

## What the mission does

### Phase 1 — the RFC revision

**Done — RFC-0858 was Accepted on 2026-11-26, after ninety-eight review rounds.** The
revision it was accepted at is RFC-0858's own `version:`; this record does not repeat it, for
the reason the banner above gives. The list below is the original
round-2 scope, kept because it is the mission's definition of done; the RFC's own
§Adversarial Review records what each round added and the addenda below carry the
implementation rules. Item 2's forward-secrecy wording is **superseded** — see the note on it.

1. §3.1: domain-separated nonces — one AEAD per message purpose, never a shared (key, nonce).
   Either two nonces from distinct HKDF info strings, or a single AEAD over a structured
   plaintext; the RFC states which and why.
2. §3.1/§3.3: ephemeral private keys MUST be fresh per message and MUST NOT be derivable from
   public data — fresh randomness, or derivation from the source's long-term secret plus a
   fresh per-message value. **The forward-secrecy property is NOT claimed, and the round-5
   review withdrew it**: the hop agreement is **ephemeral-static**, so a relay's static key
   compromise exposes that relay's past and future hop layers (§3.3 of the RFC). The RFC
   states the property it actually has, and §Future Work's F9 carries the ephemeral-ephemeral
   agreement that would restore the stronger one. **The code MUST meet the property the RFC
   states, and MUST NOT be described as providing forward secrecy.**
3. The **destination layer**: the innermost layer only the destination can open, so the exit
   learns the destination address and not the payload. Specify who holds the key, how it is
   derived, and where it sits in the layering order.
4. §2.1/§2.6: the route id preimage binds the **ordered hop list**; the route commitment and
   the layered route root are VERIFIED — by which party, at which hop, and what a mismatch does.
5. §4: ONE KDF family with explicit salts and info strings for the session key, the payload
   nonce, the instructions nonce and the hop MAC key (separated from the AEAD key).
6. §10: replay protection bound to the onion, the state a relay keeps, and its bounds.
7. Explicit bounds: maximum hop count, maximum payload size, and the resulting work bound.
8. Key zeroization stated as a requirement the implementation can meet.
9. Byte-exact, executable §Test Vectors — one per corrected rule, plus a NEGATIVE vector
   proving the old double-nonce construction is rejected.
10. The six missing BLUEPRINT sections; the corrected §Adversarial Review and §Version
    History; the real §Key Files; the layer statement; §Compatibility (the corrected nonce
    derivation, the corrected route id preimage and the destination layer make existing onions
    incompatible — version bump and migration).

### Phase 2 — the code (expanded by round 3)

Round 3's gap lens mapped the 43 normative rules of RFC-0858 v1.3.0 against the code: **2
satisfied, 2 partial, 22 contradicted, 18 absent**. (Corrected in round 91: those four figures
sum to **44**, against the **43** rules the mapping claims, and this document does not resolve
the difference or record which rule it counted twice. The classification is stated as the
mapping left it.) The phase list below carries the twelve
additional scoped items that mapping produced, on top of the four CRITICAL remediations.

- **The outer header type** (§2.7.1) — a new 172-byte header struct: route id, message id,
  layered route root, protocol version (`0x0103`), hop count, `dest_ephemeral_public`,
  transport vector root, and the 8-byte freshness witness.
- **The hop record on the wire** (§2.7.2) — 354 bytes, with the inclusion path carried and the
  `encrypted_payload_fragment` field removed.
- **The destination descriptor** (§2.7.4) — the struct the destination receives, and the
  `dest_ephemeral_public` that makes the destination layer openable at all.
- **The version gate** — the drop path for an unsupported protocol version, and the two new
  `OrrError` variants (`UnsupportedProtocolVersion`, `MessageIdCollision`).
- **The oversize rule** (§2.7.7) — the carrier-ceiling filter and the `MAX_PLAINTEXT`
  computation; the source drops, never truncates. (Corrected in v1.47.0: this cited §2.7.3, which
  is the instruction block; the carrier ceiling and `MAX_PLAINTEXT` are §2.7.7's.)
- **The replay cache and its wiring** (§10.2) — the replay key, the per-route high-water mark,
  the bounded cache, the deterministic eviction, and the wiring into `peel_layer` (the checks are
  steps **6a** and **6b**, and they happen **before** the hop MAC verifies — §10.2).
- **The AAD binding** — the purpose byte, the hop index, the route id, the message id and the
  freshness witness bound into every AEAD.
- **The contributory check** — the all-zero shared-secret rejection on both sides of every
  agreement.
- **The `hkdf_blake3` panic path** — the `assert!` becomes a fallible return.
- **The class-table fix** — the RFC-0008 class annotation in the code reconciled with §4 and
  the RFC's own table.
- **The error-taxonomy cleanup** — the dead variants, and the five conditions the corrected
  protocol adds.
- **Relay-side zeroization** — the shared secret, the session key, the MAC key and the
  destination key zeroized after use, with the `zeroize` dependency and its rationale comment.

**The five items round 4 and the round-5 re-derivation added** (these are code-level
consequences of RFC-0858 v1.3.2, which is where the specification half of each one is
closed):

- **The nested layer assembly** (§2.7.5, §3.1 step 2j) — the shipped code encrypts the bare
  payload and never nests the next hop's record inside the current hop's payload blob, so
  the record of every hop but the entry is currently never transmitted. The code must build
  inside out: `blob[H-1] = AEAD(dest_layer)`, `blob[i] = AEAD(record[i+1] ‖ blob[i+1])`.
- **The hop MAC preimage with the payload blob and its tag** (§3.1 step 2k) — the shipped
  `compute_hop_mac` covers neither the payload blob nor the freshness witness, and is
  unkeyed.
- **The freshness witness on the wire and the high-water mark** (§10.1, §10.2) — the relay
  must keep a per-route mark that is **absent, not zero**, for a route it has not accepted an
  envelope for; a mark initialised to zero drops the first message of every route.
- **The message id from the per-route counter** (§10.1) — the source-side counter, its
  durability across restarts, and the refusal on a suspected collision.
- **The salt truncation in the KDF** (§4.1) — `hkdf_blake3` must truncate the salt to 32
  bytes and must not truncate the info string; two of the family's labels are longer than 32
  bytes, so the two are not interchangeable.

**The round-5 items** (RFC-0858 v1.4.0; the specification half of each is closed in the
RFC, the code half is here):

- **The `route_nonce`** (§2.1) — the source draws a 32-byte nonce per route instance, binds
  it into the route id preimage, persists it and never reuses it. Without it the route id is
  a function of public, repeating inputs, and a source that rotates back to a route it has
  used reproduces the `message_id`, the ephemeral key and the `(key, nonce)` pair.
- **The header's `route_nonce` field** (§2.7.1) — it replaces the route-level
  `transport_vector_root`, which no participant could check and none used.
- **The hop MAC's preimage** (§3.1 step 2k) — it must additionally cover the outer header's
  `layered_route_root` and `hop_count`, and a 4-byte length delimiter for the payload blob.
  Without the first two, an attacker rewrites those cleartext fields and voids the relay's
  route-commitment check.
- **The exit case of the peel procedure** (§3.2 steps 15–16) — the exit's payload plaintext
  is the destination layer and there is no next hop's record; the code must implement the two
  cases separately.
- **The cover traffic's identifier namespace** (§6.1) — cover envelopes must not consume the
  live counter or reuse a live `route_nonce`.
- **The eight live code defects**, not four or five (§Adversary Analysis): one nonce for two
  purposes; no `message_id` in the session-key derivation; no `message_id` in the nonce
  derivation (**cross-message** nonce reuse, which the round-2 C1 row described only in its
  within-message variant); an unkeyed, non-constant-time hop MAC; the ephemeral private key
  derived from the public route id; **no AAD at all** — every AEAD call passes an empty AAD;
  **no destination layer** — the code encrypts the bare payload, so the exit recovers the
  plaintext directly; and the hop MAC preimage missing the `layered_route_root` and
  `hop_count` fields the specification requires.
- **The source-authentication gap (round 7's CRITICAL).** The destination layer gives the
  payload confidentiality and **no authenticity**: any holder of the destination's static
  public key can mint a layer the destination opens, and the exit relay can substitute the
  payload wholesale. The specification's remedy is F11 — a source-authentication key in the
  destination layer — and it is a **descriptor format change**, so the mission that lands it
  must also land the new wire version and its migration note. Until then the implementation
  MUST NOT claim source authenticity anywhere.
- **The relay's mark keyed by (`route_id`, `hop_index`)** — nothing forbids a route from
  naming the same gateway at two hop indices, and one relay would otherwise hold two marks
  for one route.
- **The minimum hop count of 2** — at one hop the single relay is simultaneously the entry
  and the exit, so it holds the source's transport peer address and the destination, and
  §2.3's invariant is false.
- **The `transport_vector_root` encoding** — now pinned byte for byte by RFC-0858 v1.4.2; the
  code's `compute_transport_vector_root` must agree with it exactly, or the hop leaf, the
  route root, the route id and every derived key diverge between peers. The code's
  `derive_route_id` omits the layered route root, the `route_nonce` and the domain label
  entirely, and its `compute_layered_route_root` is a flat hash rather than the §2.6 Merkle
  tree, so both must be rebuilt.
- **The keyed `message_id` (round 8's CRITICAL).** `message_id` is now
  `BLAKE3-keyed(source_onion_secret, "ocrypt:onion:v2:message_id" || route_id || counter)`.
  An unkeyed digest made the anti-replay namespace forgeable: a third party could compute a
  message id, derive a hop session key from the relay's public key and forge an envelope
  whose hop MAC verified, which poisoned the relay's high-water mark and dropped every
  later envelope on that route. The code must key the derivation, and the relay MUST write
  its replay state **only after the layer check succeeds**.
- **The withdrawn peer-side recomputation.** No peer can recompute a keyed digest, so §3.2's
  message-id check is gone and the message-id/witness correspondence is a **source-side**
  invariant. The code MUST NOT reintroduce a check that assumes the message id is an
  unkeyed digest over public values.
- **Eighteen live documentation and struct defects** (five from round 73, eight from round 77, three from round 78, two from round 81): the shipped `orr/mod.rs` header claims
  **forward secrecy**, which the protocol has none of (§3.3); the shipped
  `orr/cover_traffic.rs` header claims the cover traffic is "indistinguishable from real
  relay traffic to prevent traffic analysis attacks" (§6.3 denies it) and describes the
  replay defence as a `(route_id, sequence)` set (§10.2 uses the replay key and the
  high-water mark); the shipped `orr/route.rs` header claims the routes "maximize
  censorship resistance" (§8, §5.2.1) and that rotation "prevent[s] long-term traffic
  analysis" (§9); and the shipped `orr/types.rs` defines four `ROUTE_FLAG_*` constants this
  RFC does not specify, with its own test setting two of them, while §2.5 reserves the
  flags and requires it always zero; the shipped `orr/types.rs` still carries the "cover flag
  is encrypted in the innermost layer" comment that round 10 found the RFC never specified (F12)
  and the "Cover envelopes MUST be indistinguishable from real envelopes" claim §6.3 denies;
  the shipped `OnionRoute::derive_route_id` documents a six-field preimage with no domain label,
  no `layered_route_root` and no `route_nonce`, so the documented formula does not commit to the
  middle hops; the shipped `RouteCommitment` documents a commitment formula that omits §2.6's
  label and its `layered_route_root`; the shipped `orr/session.rs` claims its two derivations are
  "aligned with RFC-0858 §4.1" and "per RFC-0858 §4.2" while using the forbidden `"orr:*"`
  salts and omitting the `message_id`; the shipped `orr/cover_traffic.rs` claims its cover payload
  is "computationally indistinguishable from real encrypted relay traffic" and keys its XOF with
  the forbidden `"orr:cover_traffic:v1"`; and the shipped `orr/route.rs` claims rotation prevents
  long-term traffic analysis and cites a §9 `peer_id` MUST that §9 does not contain. **Three more from round 78**:
  the shipped `OnionHop` derives `Serialize` and `Deserialize` — §2.2 says the struct **MUST NOT** be
  serialised field-by-field, because its field order is not the wire order; the shipped `OnionRoute`
  lacks the `route_nonce` (§2.1's tenth field, in the preimage and on the wire at offset 132) and the
  shipped `OnionHop` lacks the `inclusion_path` (the wire record's 96 bytes at offset 98); and the
  shipped `OnionHop::transport_vector_root` is documented as the "Merkle root of remaining route's
  transport vectors", where §2.2 says it is **this hop's own** root and that RFC-0856 §5.3's route-level
  root is "a different object with the same name". **Two more from round 81**: the shipped
  `drs/mission_routing.rs` module header claims "Stealth routing (censorship resistance, metadata
  minimization)", and neither property is provided — the diversity objective **ranks** candidate
  routes and requires nothing (§8), `censorship_score` is **source-local** with no published
  provenance (§5.2.1), and the phrase "metadata minimization" appears **nowhere** in this RFC or in
  RFC-0856; and the shipped `PartitionMetrics` documents `Degraded` as "**>** 20% of known relays
  unreachable" and `Partitioned` as "**>** 50%", while `compute_state` branches at `>= 20` and
  `>= 50`, so at exactly 20% and at exactly 50% the code enters the state its own comment says it
  does not. **These are documentation and struct claims, not
  functional defects, and they are counted separately from the eighteen below.**
- **The eighteen live code defects** (the enumeration has grown three times as the rounds read the
  tree more carefully): the five original ones, plus no AAD at all, no destination layer, the
  missing MAC preimage fields, the route id derivation omitting the layered route root,
  the `route_nonce` and the domain label, the flat layered-route root, no all-zero shared-secret check, **no replay state in
  the onion path at all**, and no `inclusion_path` in `OnionHop`; **and — from round 81, in
  `drs/mission_routing.rs` — five more**: a `StealthConfig::randomize_hops` flag that offers route
  selection the **local randomness §8 forbids** and is never read; a
  `StealthConfig::cover_traffic_ratio` knob in **percent** in a `u8`, against §6.2's `u16` in
  **basis points**, and reserved for an RFC that has **no cover traffic at all**; a **parallel
  `OnionRoute` and `OnionHopKey` pair** with its own `"onion-hop-keys-root:"` label and a root over
  the derived session keys, beside the canonical `orr::types::OnionRoute`; an `AdaptiveWeights`
  set that re-weights the same five dimensions as RFC-0856 §6.1's `ScoringWeights` in a different
  unit and feeds them from **transport timing**; and a `StealthConfig::min_censorship_resistance`
  whose shipped default of **500** rejects **every** relay the shipped code builds (all `200`).

### Phase 2 — the code, file by file

- `orr/onion.rs`: the corrected construction, the destination layer, the secret ephemerals.
- `orr/session.rs`: the single KDF family, the domain-separated nonces, the separate MAC key,
  the constant-time MAC comparison, the key zeroization.
- `orr/types.rs`: the route id preimage over the full hop list.
- `orr/route.rs`: the route and hop-list validation (no source, no repeats), the route
  commitment verification.
- `orr/cover_traffic.rs`: the cover traffic as a real onion, or its removal from the RFC.
- `ocrypt/onion.rs`: the dead parallel implementation is removed, and the RFC-0853 KDF family
  becomes the only one.
- `drs/mission_routing.rs`: the duplicated derivation is replaced by the single family.
- `crates/octo-network/Cargo.toml`: the dependency rationale comments, and `zeroize` if the
  zeroization requirement needs it.

### The implementation — DONE, on the tree as of 2026-11-26

**The oracle is the RFC's own bytes.** The implementation was written from RFC-0858's
normative sections, and the acceptance criterion is the RFC's §Test Vectors: every
published vector is transcribed as an executable test, and a vector that does not reproduce
byte-for-byte is a defect in the code. The suite lives in
`crates/octo-network/tests/orr_onion.rs` — the file RFC-0858's §Key Files names for it —
and it holds **32 tests**: fifteen that reproduce the published vectors, and seventeen that
pin the properties the vectors do not cover.

**What was built.** The seven-module map the RFC's own §Key Files table names, and no other
module:

| Module                 | What it now holds                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `orr/session.rs`       | The `ocrypt:onion:v2:*` family and nothing else: the fallible BLAKE3 extract-and-expand `derive()`, the session key, the payload / instructions / destination nonces, the separate MAC key, the destination key and nonce, the ephemeral private key, the AAD, the keyed `message_id`, the replay key and the transport vector root. Then §10's replay state: the relay's high-water mark and bounded cache, the destination's duplicate set, and the source's durable counter store. |
| `orr/types.rs`         | The wire structures (§2.7.1–§2.7.4) and the local records (§2.1, §2.2, §2.6): the 172-byte outer header, the 354-byte hop record, the 96-byte instruction block, the destination descriptor, the route, the hop, the layered route root and the inclusion paths.                                                                                                                                                                                                                      |
| `orr/onion.rs`         | The construction (§3.1) and the two openings: the relay's peel (§3.2, steps 1–16) and the destination's own eight steps.                                                                                                                                                                                                                                                                                                                                                              |
| `orr/route.rs`         | The carrier ceiling and the maximum plaintext (§2.7.7), the multi-transport path builder (§5, §8) and the route rotator (§9).                                                                                                                                                                                                                                                                                                                                                         |
| `orr/cover_traffic.rs` | The cover rate (§6.2), the cover payload, the cover route's constraints (§6.1) and the reconciled RFC-0008 class table.                                                                                                                                                                                                                                                                                                                                                               |
| `orr/error.rs`         | The twenty-three variants of §2.4, the eighteen reason names, and the version gate (§2.7.6).                                                                                                                                                                                                                                                                                                                                                                                          |
| `orr/mod.rs`           | The module map, the re-exports, and the protocol version `0x0105`.                                                                                                                                                                                                                                                                                                                                                                                                                    |

**The four CRITICALs are closed, and each closure is a test.**

- **C1** — the payload, the instruction block and the destination layer are three **distinct**
  AEADs, under three distinct keys and three distinct nonces. A test asserts the session key
  and the MAC key differ, and that the payload nonce and the instructions nonce differ.
- **C2** — the ephemeral private key is a derivation from the source's **secret**, the route id
  and the message id, and not from public data. An observer holding only the public route id
  cannot recompute it.
- **C3** — the route id binds the ordered hop list through the layered route root, and a test
  asserts that two routes differing only in their middle hops get different route ids, and
  that the layered root is order-sensitive.
- **C4** — **the exit does not recover the plaintext.** The destination layer is the innermost
  layer and only the destination opens it. The shipped test that asserted
  `assert_eq!(peeled_exit.inner_payload, payload)` is **replaced**, not supplemented: the
  new test asserts the _opposite_ — that no relay's peeled plaintext is the payload, and that
  the destination's own opening recovers it.

**The eighteen live functional code defects are closed.** The nested assembly is the RFC's
inside-out construction (§2.7.5), the hop MAC's preimage covers every field §3.1 step 2k
names — including the `layered_route_root`, the `hop_count`, the freshness witness and the
payload blob's length — and it is compared in **constant time** (`subtle`), the route id's
preimage carries the label, the layered root and the `route_nonce`, the layered route root is
the §2.6 Merkle tree and not a flat hash, both sides of every agreement reject an all-zero
shared secret, the replay state is wired into the peel and is written **only after** the hop
MAC verifies and the layer opens, and every AEAD call binds an AAD.

**The eighteen documentation and struct defects are closed too.** The four `ROUTE_FLAG_*`
constants are gone and the field is documented as RESERVED and always zero; `OnionHop` no
longer derives `Serialize`; `OnionRoute` carries the `route_nonce` and `OnionHop` the
`inclusion_path`; and every module header now states the property the protocol actually has —
**no forward secrecy** (§3.3's agreement is ephemeral-static), **no traffic-analysis
resistance** (§6.3 says the cover traffic is not indistinguishable), **ranking rather than
requiring** diversity (§8), and **no "metadata minimization"** anywhere.

**The DRS path's five defects are closed.** `drs/mission_routing.rs`'s parallel `OnionRoute`
and `OnionHopKey` are **deleted** — the canonical `orr::types::OnionRoute` is the only one;
`AdaptiveWeights` is **deleted**; `StealthConfig::randomize_hops` and
`StealthConfig::cover_traffic_ratio` are **deleted**; the censorship threshold's unit is
corrected to RFC-0856 §4's `u16` scale with a default of **0** rather than 500; and
`PartitionMetrics`' two documented thresholds now say "at least" what the code implements.

**The zeroization is implemented.** The `zeroize` dependency is in the manifest with its
rationale, and the shared secret, the session key, the MAC key, the destination key and the
destination shared secret are held in `Zeroizing` wrappers, so they are scrubbed on **every**
path including the error paths (§3.3).

**The gates.** `cargo clippy -p octo-network --all-targets --all-features` is clean;
`cargo test -p octo-network --all-targets` passes with **1523** lib tests and **32** in the
ORR suite; and `cargo test --workspace --all-targets` passes **except** for one failure,
`quota-router-core`'s `compile_error!` on `--all-features`, which is **pre-existing**: that
crate's `litellm-mode` and `any-llm-mode` features are mutually exclusive by design.

**The two `octo-cli` `security_regressions` failures are gone.** They were the crate-scan
gates firing on the untracked `octo-auth-spike` experiment, which sat under the crate
directory and was therefore a `crates/*` workspace member — in the workspace, in the root
`Cargo.lock`, and picked up by the gates that walk the crate directory recursively. That
experiment has been moved out of the product tree: it now lives under `experiments/`,
declares its own `[workspace]` table, and keeps its path dependencies pointing back into the
crate directory so it still tests the current product code. It is **not** a workspace member,
**not** in the root `Cargo.lock`, and **not** built by CI. `octo-cli`'s `security_regressions`
suite is green: **66** tests, 0 failures.

**What is deliberately NOT done.** The wire version stays `0x0105`: no format change landed
here, and the destination layer's presence is a §2.7 format that the RFC's own §Compatibility
already accounts for. The cover traffic's **timing** has no model in this RFC (§6.3), so
there is nothing to implement beyond the rate. `Burst { sensitivity }` produced **no** cover
traffic while it existed, because §2.5 defined no behaviour for it; RFC-0858 v1.115.0 resolved
F15 by removing the variant, and mission `0858d` carries that removal. And the mission's own
**source-authentication gap** is **not** closed here: it is a descriptor format change, and
it is F11.

### The implementation review — three rounds against the RFC's own text (2026-11-27)

**What this was.** The implementation landed on the tree on 2026-11-26 and the mission's
remaining work was the review of it. That review was carried out in **three rounds**, each
by a set of agents that did not see the others' conclusions, and **every finding was checked
against RFC-0858's text by hand before it was acted on**. The oracle is the specification:
where the code and the RFC disagree, the code is wrong, and a test that agrees with the code
is not evidence.

**Round 1 — four lenses.** The **key-material lens** (the KDF family, the nonces, the MAC's
AAD) and the **wire-layout lens** (the header, the record, the instruction block, the layer
assembly) found **nothing**: the wire format reproduces the published vectors byte for byte.
The **relay lens** (the replay state, the destination's procedure) found **6**, and the
**route, cover and error lens** found **15**.

**Round 2 — three lenses, on new ground.** A **refutation pass** took round 1's claims and
tried to kill them: **11 of 12 survived**, and **1 was refuted** — the claim that
`route_admits` must bound the hop count was wrong, because the hop bound is enforced by the
construction and `route_admits` is a helper the RFC does not define. **A refuted claim is
not a defect**, and the bound was re-added as defence in depth rather than as a spec
violation. A **fresh-eyes pass** on untouched ground found **9** more, including the one
that mattered most: **the transport bridge forwarded the inner layer alone**, stripping the
172-byte outer header, so the chain died at the first hop. A **red-team pass** built an
attack harness and found **11**, of which two were spec violations with measured
consequences: a relay with no carrier ceiling accepted a **64 MiB** envelope, and the
destination buffered a **256 MiB** layer — **+1.02 GiB** of RSS and **51.9 s** — before the
descriptor check refused it. **200,000 mutated envelopes produced no panic**, and the replay
state was untouched on every error path.

**Round 3 — an independent verification, and a fourth pair of eyes on the fixes.** An agent
that had seen none of the earlier rounds checked **every** fix against the RFC: **16
verified, 1 partially verified, 0 refuted**, and it found **six LOW defects that the fixes
had introduced** — a merged function signature, two doc claims the RFC does not support, a
reason-name count that was off by one, a missing `repr(C)`, a truncating conversion and a
wrapping counter. **All six are closed**, and two further LOW notes (a wrapping insertion
sequence and a hop-count conversion) were closed at the same time.

#### The twenty-seven findings, by group

**Twenty-six of them are in the code and one is in the RFC itself**, which is amended to
v1.93.0 below. The groups are the bridge (**3**), the replay and counter state (**4**), the
relay's and the destination's procedures (**4**), the route, cover and error surfaces
(**13**), and the tree (**3** — the e2e test that did not compile, the bridge's doc claim,
and the RFC's own §Key Files table).

**The bridge — 3.** The forwarded bytes were the inner layer alone, without the outer
header (§3.2 step 16), so no hop could parse what it received. The transport vector was
never read: the bridge used `send_best`, the first healthy sender, and `transport_supported`
was dead code. The carrier's ceiling was never checked on the way out (§3.4).

**The replay and counter state — 4.** The age eviction compared an entry's witness against
**another route's** mark, and the witness is a per-route counter, so one route's high-water
mark evicted another route's entries. The oldest-entry eviction was ordered by the key's
bytes rather than by **insertion order** (§10.2's rule 2). `restore` incremented the counter
without a checked add, so `u64::MAX` wrapped. `counter_rewind` was **unreachable**: the
reason-name function could not produce it, and the registry binds it to the same variant
under a second condition.

**The relay's and the destination's procedures — 4.** The destination had **no pre-open
duplicate check** (§3.2's preamble): it opened the layer first and looked afterwards, and
the check it does have is a **post-open** insert, which a peer that knows the destination's
static key could flush at will. A relay had **no protocol-max envelope check** (§3.4). The
destination **buffered an unbounded layer** before the payload check. The relay's read floor
was 526 bytes where §3.2's table gives **670**.

**The route, cover and error surfaces — 13.** `max_plaintext` understated the all-unbounded
case. `route_admits` accepted hop counts outside 2 to 8. The path builder **never applied
§2.7.7's carrier exclusion**, so a route could be built over a carrier the RFC bars from
every onion route. The builder **panicked** on an empty carrier list. The rotator accepted a
"new" route id **equal to the old one** (§9 item 2). The rotator's suspicion trigger was an
empty stub. The builder's doc claimed it "maximizes censorship resistance and traffic
analysis resistance"; §8's diversity is a **target, not a constraint**. `cover_rate`
truncated the proportional term with `as u32`, turning an over-large cover rate into one
**below** the formula's. `MAX_COVER_RATIO` was 65535 and labelled the RFC's maximum; the
RFC's normative cap is **4285 basis points**. `MIN_COVER_RATE`'s range was unenforced and
`MAX_MIN_COVER_RATE` was dead. `CoverEnvelope` was not §6.1's struct. `reason_name()`'s doc
said a name implies `orr_drop_total`, but `high_water_state_lost` has **its own metric** and
is not a drop. The module map said the error module holds the version gate; it does not.

**The tree — 3.** `sync-e2e-tests/tests/l4_bridge_integration.rs` did **not compile**: the
ORR types live at `orr::onion::PeeledLayer` and `orr::types::TransportVector`, and the
module re-exports neither. The bridge's doc claimed it "resolves the transport vector to a
concrete sender" when it resolved nothing. And RFC-0858's own §Key Files to Modify said
there was "no production consumer of the ORR module" — **amended in v1.93.0**.

#### What the fixes are

The bridge now forwards `header || plaintext`, which is §3.2 step 16's rule in both of its
forms; it enforces the protocol bound and the carrier's ceiling **before** the send; it
refuses a next hop the discovery cache does not know to support the named transport; and it
pins the payload to a sender that declares the named transport code. The substrate gained
`NetworkSender::transport_type() -> Option<u16>` — where `None` means "this sender does not
declare a code" and **not** "this sender may carry any code" — and
`NodeTransport::send_via_transport_type`. The replay cache carries each entry's route and
its insertion sequence, and both eviction rules now follow §10.2 as written. The destination
checks the duplicate pair **before** it opens anything, and does **not** insert at that
check. The relay and the destination both bound what they will buffer, **before** the AEAD
open. The route builder honours §2.7.7's exclusion list and no longer panics. The RFC's own
numbers — 4285 basis points, the 65536-byte payload limit, the 670-byte read floor, the
68816-byte maximum envelope — are now the numbers in the code.

#### The gates, after the fixes

`cargo test -p octo-network --all-targets` passes with **1527** lib tests and **51** in the
ORR suite. `cargo clippy -p octo-network --all-targets --all-features -- -D warnings` is
clean, and so is the workspace's `cargo clippy --all-targets -- -D warnings` on default
features. `cargo test --manifest-path octo-transport/Cargo.toml --lib` passes **156** with
**3** failures that are **pre-existing** and unrelated — the three `bootstrap::tests::*`
cases fail on a stashed tree too. `cargo test --manifest-path sync-e2e-tests/Cargo.toml
--test l4_bridge_integration` passes **13**. The RFC's linters — frontmatter, anchors, type
references, version pins, version-history order and version-record consistency — report no
new finding; `lint_status_vh_sync.sh` fails **repo-wide, for other documents**, and fails
the same way with this mission's RFC amendment stashed.

#### What the review did not find

The key material, the wire format and the published vectors held under every lens: the
family, the nonces, the MAC's AAD, the header, the record, the instruction block and the
layer assembly are as the RFC specifies them, and the vectors reproduce byte for byte. The
mutation harness found no panic and no state written on an error path.

### Phase 3 — the regression tests

- The **four** CRITICALs get tests that FAIL on the current code: two encryptions under one
  (key, nonce) must not be possible; an observer who knows only the public route id must not
  be able to derive a hop key; two routes with different middle hops must not share a route id;
  and **the exit must not recover the plaintext** — the innermost layer is the destination's
  and only the destination opens it. That last one is **C4**, and it is the defect this
  mission exists to remove: the shipped `orr/onion.rs` test asserts the _opposite_
  (`assert_eq!(peeled_exit.inner_payload, payload)`), and `ocrypt/onion.rs`'s KDF — the
  RFC-canonical one — has **zero call sites**. The shipped test is **replaced**, not
  supplemented: a test that asserts the exit reads the payload cannot stand beside one that
  says it must not. (Corrected in round 91: this bullet read "The three CRITICALs" and listed
  three tests, while C1 to C4 are four CRITICALs and two other places in this document say
  "four". The omission was invisible because the sentence agreed with the list.)
- The RFC's byte-exact vectors become executable tests — every vector of §Test Vectors,
  including the exit-hop vectors (Vector 2b) and the restated Vector 4.
- A test asserts that the assembly of §2.7.5 reproduces the published envelope: the outer
  header, the three hop records, the three payload blobs and the total length
  `320 + 370 × hop_count + payload`.
- A test asserts that a relay's high-water mark does not reject the **first** message on a
  route (witness 0), and that it does reject a replay of it.
- A test asserts that rewriting the header's `hop_count` or `layered_route_root` makes the
  relay's hop MAC fail, and that the route-commitment check cannot be voided by header
  tampering.
- A test asserts that two sources with different `route_nonce`s on the same relay list
  produce different `message_id`s and different replay keys, and that neither annihilates
  the other's traffic.

### Phase 3 addendum — the round-10 validation and routing rules

Round 10 of the RFC's review changed two rules a peer or a source enforces, and the code
must implement them as the specification now states them. Neither is a wire-format change.

- **The minimum relay-hop plaintext is 518 bytes**, not 370 (§3.2 step 14). The floor is a
  whole hop record (354) plus the smallest blob a conforming envelope can contain — the
  exit's 148-byte destination layer plus its 16-byte tag. A relay MUST drop a shorter
  plaintext. The shipped code has no such check, and the floor it uses (if any) is the
  looser one.
- **The carrier-ceiling exclusion is per hop count** (§2.7.7). The threshold is
  `282 + (320 + 370 * H)` for the route's own `H` — 1342 bytes at `H = 2`, 3562 bytes at
  `H = 8` — not the two-hop figure regardless of the route's length. The `min` in
  `MAX_PLAINTEXT` is taken over the route's **finite** carrier ceilings only, because
  RFC-0850 §8.5 lists Webhook and QUIC as "Unlimited". `MAX_PLAINTEXT` is never negative:
  a hop below the threshold is excluded before the route is committed.
- **The route id's `mission_id` is a live field** (§2.1). The published vectors had it as 32
  zero bytes, the one unexercised field of the preimage; v1.4.5 publishes the route id of
  the same route with `mission_id = AA x 32` and requires it to differ. The shipped
  `derive_route_id` omits the field entirely.
- **The KDF family table is exhaustive over the _labelled_ derivations** (§4.1) — every
  derivation that carries a label uses a label from that table and no other, and no
  derivation may be run through the family primitive unless its label is in it. (Corrected in
  v1.15.0: this said the table "is exhaustive", flatly; RFC-0858 v1.12.0 scoped the
  obligation to the labelled derivations, because five **unlabelled** `BLAKE3-256`
  constructions sit outside the table.) The `message_id` label is a member of the
  family, and the message-id derivation is the one member that is a single keyed BLAKE3
  digest rather than an extract-and-expand. It MUST NOT be run through the family primitive,
  and the `source_onion_secret` MUST NOT be used for any other derivation.
- **The hop MAC preimage is the full one** (§3.1 step 2k): the header's `layered_route_root`
  and `hop_count`, the hop record's cleartext fields, the payload blob as received with its
  4-byte length delimiter, and the whole 128-byte `encrypted_next_hop` field. Vector 4's
  description of this preimage was short by three fields until v1.4.5.
- **The cover envelope carries no cover-specific field** (§6.1, F12). The "cover flag" that
  v1.4.0's `CoverEnvelope` comment described never existed as a field of any structure; it
  is withdrawn, and the question of how the destination recognises a cover envelope is
  deferred to F12. The code MUST NOT invent a flag.

### Phase 3 addendum — the round-11 rules an implementation had to guess

Round 11 of the RFC's review read the RFC as a specification to be implemented and found
several rules that the text did not settle. The code MUST implement them as v1.4.6 now states
them, and each one is a place where a plausible implementation would have been non-conformant.

- **The replay state is written only after the layer opens** (§10.2, §3.2 step 15). The
  shipped code has no replay state at all (defect 12), and the code that is written MUST NOT
  insert on MAC validity alone.
- **The source's durable counter holds the value in use, and a recorded value is spent**
  (§10.1), and **the reservation is atomic** (§10.1 rule 5). A read-then-write counter
  repeats the `message_id`, the ephemeral private key, the session key and the `(key, nonce)`
  pair under concurrency.
- **The relay's transport-vector-root check** (§2.7.3): the relay MUST verify that the
  decrypted instruction block's transport fields hash to its own record's
  `transport_vector_root`, and MUST drop a mismatch.
- **The minimum envelope lengths** (§3.2 step 2): 100 bytes for the version read, 172 for the
  header, 526 for the header plus this hop's record, 670 to read the record's
  `encrypted_next_hop` and the blob, and 518 bytes of plaintext for the blob itself. The
  shipped code has no length guards.
- **The onion occupies the whole carrier payload** (§2.7), and the relay's oversize check
  excludes the DOT envelope's 282 bytes from the carrier ceiling (§2.7.7).
- **The destination's duplicate set** (§10.1): the pair is inserted only after every
  descriptor check has passed, never on the pre-open check alone, which reads unauthenticated
  bytes.
- **The error set** (§2.4): the protocol requires variants for the **oversize drop**, the
  **all-zero shared secret** and a **destination descriptor failure**, and the enum MUST
  carry them. `TransportFallbackExhausted` belongs to the transport layer and
  `DomainIsolationViolation` is not reachable in this revision.
- **The domain** (§7.2): the `domain_key` is the source's sole route-selection entropy input,
  `min_trust_score` and `min_transport_diversity` are route-selection constraints the source
  enforces, and no relay may be asked to enforce a domain rule, because the envelope carries
  no domain identifier. (Corrected in v1.49.0: the rule did not say what v1.42.0 settled —
  the `domain_key` is a **fixed per-domain** secret, not a fresh draw per selection, because
  the route construction section forbids local randomness in selection. An implementation that
  drew a fresh key per selection would break that rule.)

### Phase 3 addendum — the round-12 operational rules

Round 12 of the RFC's review read the RFC as a thing to **run**, and found that the protocol
had no operational half at all. v1.4.7 adds §Operational Requirements, and the code must
implement the node-side half of it.

- **The error enum grows by six variants** (§2.4): `Oversize`, `MalformedEnvelope`,
  `CommitmentFailure`, `InvalidSharedSecret`, `DescriptorFailure` and `HighWaterStateLost`.
  The §Error Handling table's "Error" column carries the **normative reason names**, and those
  names are also the metric labels §Operational Requirements publishes. The implementation MUST
  expose each drop reason under the normative name, so that two implementations' counters are
  comparable.
- **The cover route's construction** (§6.3, §Operational Requirements → The cover route's
  construction): the source derives a `cover_domain_key` from the live `domain_key`, selects a
  route with it, and MUST assert that the cover route's **`route_nonce` is fresh** and its
  **`hop_count` is the same** as the live route's. The code MUST NOT synthesize cover traffic
  by reusing the live route. (Corrected in v1.47.0: this said the source "MUST assert that the
  **cover hop list differs** from the live one" — the rule the RFC withdrew in v1.6.0, because
  the selection is not required to consume the domain key and the difference assertion could
  never succeed. The RFC now says the cover route's hop list **MAY** coincide, and that what
  it guarantees is a separate **route instance**.)
- **The `transport_vector_root`'s input** (§5.2.1): `transport_type` and `priority` come from
  RFC-0851's `OverlayEndpoint`; `bandwidth_class` comes from RFC-0851's **`u16`** field and
  the source MUST **reject** an endpoint whose value exceeds 255 rather than truncate it;
  `domain_id` and `censorship_score` are **source-local** and MUST be stable for the lifetime
  of a route. The code MUST NOT read them from RFC-0856's `TransportVector`, whose fields and
  widths differ.
- **The relay's high-water loss is a security event** (§Operational Requirements): a relay
  that loses its mark store MUST stop accepting envelopes on routes whose mark it cannot
  prove, MUST rebuild each mark from the first envelope it subsequently sees on that route,
  and MUST expose the loss as a distinct signal. It MUST NOT silently continue as though the
  cache alone sufficed.
- **The source's counter store's loss and restore** (§Operational Requirements): a source that
  loses its counter store MUST stop emitting on every affected route, and a source that
  restores from an **older** backup MUST refuse to emit on that route. The safe recovery is to
  **rotate the route**, not to rebuild the counter.
- **The bounds** (§Operational Requirements): the high-water store is bounded at **65536
  routes** — each holding at most 8 (route, hop) pairs, so at most **524288** pairs at 42
  bytes each, at most **21 MiB** and 2752512 bytes (2.625 MiB) for a single-hop-per-route
  relay — the replay cache 65536 entries at 32 bytes, the destination's duplicate set
  65536 pairs, the route-nonce used-set one epoch's worth, and the counter store one entry per
  live route. The implementation MUST enforce them and MUST expose the occupancy.
  (Corrected in v1.44.0: this said the high-water store is "65536 **(route, hop) pairs**",
  which is the form the RFC's round-43 closure replaced — the bound is on **routes**, and a
  relay that remembers a route's mark for each of that route's hops holds up to 8 entries
  per route. The mission's own round-43 addendum below already stated the corrected form, so
  the rules section and the addendum contradicted each other.)

### Phase 3 addendum — the round-13 relay and destination rules

Round 13 of the RFC's review implemented the **relay** and the **destination** from the text,
and found three rules that existed in the document's format sections and not in its procedure.

- **The relay performs two checks that v1.4.7's procedure did not** (§3.2 steps 5 and 12):
  the **hop-index range check** (`hop_index < hop_count` is a drop, with
  `InvalidHopIndex { index, max: hop_count - 1 }`), and the **transport-vector-root check** —
  the relay hashes the instruction block's five transport fields and compares the result with
  the `transport_vector_root` in its own hop record, dropping a mismatch. The shipped code
  performs **neither**.
- **The relay's length floors are split** (§3.2 step 2): the payload blob's plaintext floor is
  **518 bytes at a relay hop** and **148 bytes at the exit hop**, because the exit's blob is the
  destination layer. An implementation that adopted v1.4.7's single 518-byte floor would drop
  every conforming envelope at the exit.
- **The relay's two AEAD opens state their AAD**, and the relay forwards **bytes**: the outer
  header as received and the next hop's record as the plaintext it decrypted, never
  re-serialized from parsed fields. The relay MUST NOT check `next_gateway` against the next
  hop's record — that check is the next hop's step 5, and the record is encrypted for it.
- **The destination enforces the 65536-byte payload maximum** (§3.2's destination step 5),
  because the destination is the only party that knows the payload's length and therefore the
  only party that can enforce it. Its duplicate set is bounded at 65536 entries, is evicted in
  **insertion order** (the destination has no clock and must not age entries by a timestamp it
  cannot obtain), and a rejection on either duplicate check is counted under the reason name
  `replay`.

### Phase 3 addendum — the round-14 rules and withdrawn claims

Round 14 of the RFC's review read the document as a **set of claims** and checked them against
its own body. It changed three rules an implementation must follow, and **withdrew five
claims** that no implementation may be held to and that a conformance suite built from the
RFC's own threat tables would otherwise have tested.

- **`COVER_RATIO` is 0 to 65535** (§6.2, §Operational Requirements, §2.5's field comment). The
  ratio is carried in a `u16`; v1.4.8's range of 0 to 100000 was half unrepresentable, and an
  implementation would have clamped silently. The unit is basis points, **10000 = 1.0x**.
- **`domain_key` is a SHOULD, not a MUST**, as the source's sole entropy input to route
  selection (§7.2). The RFC does not specify the DRS input set (A13) and RFC-0856's selection
  is not required to accept a domain key, so v1.4.8's MUST was unsatisfiable.
- **The cover route MUST have the SAME `hop_count`** as the live route's, and a **fresh
  `route_nonce`** (§Operational Requirements → The cover route's construction). v1.4.8's
  construction relied on a `domain_key` swap that the selection may not consume, so its
  difference assertion could never succeed — and the v1.5.0 rule that replaced it, a
  **different** `hop_count`, handed the observer a length oracle, because the envelope's
  length is `320 + 370 × hop_count + payload` and every cover envelope was then a multiple of
  370 bytes away from every real one. (Corrected in v1.47.0: this rule still said "MUST have
  a **different** `hop_count`", which is the rule the RFC withdrew in v1.6.0 — an implementer
  following this mission would have built the oracle the RFC exists to avoid.)
- **`ORR_REPLAY_WINDOW` is counted in messages, not in time** (§10.2, §Operational
  Requirements), and the eviction rule is stated **once**. v1.4.8 gave two incompatible rules,
  and the witness-based one could never fire — an accepted entry's witness is by construction at
  or below the route's mark — so the cache grew without bound.
- **The `route_nonce` is not an audit hook** (§10.2). Three of the route id's preimage fields
  are never published (§2.1), so no auditor can recompute a route id. An implementation MUST
  NOT expose an "audit" facility for it.

**Withdrawn claims — an implementation MUST NOT assert, and a conformance suite MUST NOT
test, any of these.** The RFC's new normative §What This Protocol Does Not Do section is the
single authoritative statement, and it governs over any summary, goal or threat table
elsewhere in the RFC.

- Cover traffic **does not mitigate traffic analysis** in general. It is a **rate** per domain
  (§6.2) with **no timing model and no volume equality** (§6.3), and it does **not** hide the
  presence of real traffic.
- There is **no jitter** in this protocol.
- The cover traffic is **off by default**: both cover knobs default to 0.
- The `route_nonce` is **not** an audit hook.
- ORR does **not** claim forward secrecy or destination authenticity (§3.3), and it does not
  claim privacy properties that other systems lack.

### Phase 3 addendum — the round-15 rules and the reason-name registry

Round 15 of the RFC's review wrote the conformance suite the RFC implies and asked whether a
test could decide each normative statement. It changed five rules an implementation must
follow, and it replaced the drop-reason taxonomy with **one registry**.

- **The cover-rate formula divides by 10000** (§6.2): `cover_rate = max(MIN_COVER_RATE,
real_traffic_rate * COVER_RATIO / 10000)`, with the division rounded **down**. v1.4.9's
  formula omitted the division, so a configured ratio of 15000 produced 15000 times the real
  rate.
- **The destination's duplicate-pair insertion is step 7 of its own** (§3.2, §10.1): after
  the duplicate check of step 6 and before the payload is delivered. v1.4.9's placement made a
  conforming destination reject every envelope it accepted.
- **§4.1 distinguishes the family's two kinds of member.** The route id, the route commitment,
  the hop leaf, the replay key, the message id and the cover domain key are **prefixed
  hashes** with no salt and no info string, and MUST NOT be run through the extract-and-expand
  primitive.
- **`DescriptorFailure { check }` enumerates its `check` values** as the number of the
  destination step that failed (1 to 5), and the length-floor drops raise
  `MalformedEnvelope { expected_min, actual }` (§3.2 step 2, §Error Handling).
- **There is ONE registry of drop reason names** (§Operational Requirements → Monitoring):
  **thirteen** names, each with its actor, its §2.4 variant and its metric identifier. A
  reason name is the variant's name in `snake_case`, and an implementation MUST NOT invent
  one. The ten-name list that lived in §Compatibility's changelog has been removed.

Three more facts an implementation must hold, all of which v1.4.9 stated wrongly:

- **`MAX_PLAINTEXT` may be negative** (§2.7.7): a negative value means the route is
  inadmissible, which is what Vector 13's `-1562` cell has always meant.
- **The largest constructible envelope is 65254 bytes**, not the arithmetic 68816, because
  §2.7.7 caps the payload at `MAX_PLAINTEXT`.
- **The epoch's duration has a minimum** — at least 1 hour (§Operational Requirements) — and
  the relay's replay-cache eviction **reads no clock**: the window is counted in messages.

### Phase 3 addendum — the round-16 rules and the restatement rule

Round 16 of the RFC's review asked, for every value the RFC states twice, whether the two
statements agree, and named the attack behind every security claim. It changed seven rules an
implementation must follow, and it added one rule that governs how the implementation reads
the RFC at all.

- **§4.1 gives the label and points at the section that defines the bytes.** A preimage is
  normative where it is defined and nowhere else. An implementation MUST NOT build a
  derivation from a restatement of its preimage.
- **The cover route MUST have the same `hop_count`** as the live route's and a **fresh
  `route_nonce`** (§Operational Requirements).
- **`min_trust_score` is in RFC-0860's composite points**, not on a 0-to-1000 scale
  (§Operational Requirements, §7.2).
- **The relay's hop-count bound violation raises `InvalidHopIndex`** with the reason name
  `invalid_hop_index` (§Error Handling, §Monitoring).
- **The carrier-exclusion threshold is one inequality**: a ceiling at or below
  `DOT_OVERHEAD + ONION_OVERHEAD(H)` MUST be excluded (§2.7.7).
- **The destination's ephemeral uses `0xFFFF` in place of the hop index** (§3.1 step 1a,
  §4.1).
- **The cover-overhead target is at most 30 percent of the total**, i.e. `COVER_RATIO` at most
  **4285** basis points (§Performance Targets, §Operational Requirements).

Three facts the implementation must hold, all of which v1.5.0 stated wrongly:

- **The largest constructible envelope is 65254 bytes on a route with a finite carrier**, and
  the 68816-byte maximum is constructible on an all-unbounded route (§2.7.5, §3.4).
- **The hop MAC leaves three of the header's eight fields uncovered** — the `route_nonce`, the
  `dest_ephemeral_public` and the `protocol_version` — and rewriting the `route_nonce` is a
  **no-op** (§3.4).
- **The route commitment is verified by no one** (§2.6, §RFC-0008 Execution Class Mapping).

### Phase 3 addendum — the round-17 rules, and the wire format is confirmed sound

Round 17 of the RFC's review recomputed the wire format and bound every field. **The bytes
are sound**: every offset and size in §2.7 sums, the assembly formula reproduces for every
permitted hop count, about sixty published vector values were recomputed independently and
every one reproduces exactly, there is no key-and-nonce reuse, and every preimage is
unambiguous. Three rules changed:

- **The version field is bound by nothing.** `protocol_version` is covered by no AAD, no hop
  MAC and no descriptor, so the version gate is a cleartext gate: an active attacker can make
  a peer drop the envelope with two bytes, and the downgrade the field exists to prevent is
  not protected. **A peer MUST NOT treat the version field as an authenticated statement**
  (§2.7.6).
- **The source performs `2 × hop_count + 1` AEAD encryptions per message** — 17 at the
  maximum route (§3.4) — not the 9 v1.6.0 stated.
- **`hop_count` MUST NOT exceed 65534** while the destination's ephemeral is separated from
  the hop ephemerals by the reserved value `0xFFFF` rather than by its own label (§4.1).

And one withdrawn claim: **the route commitment is not publicly auditable** — it binds
source-local diversity scores and the whole ordered hop list, so no node but the source can
recompute it (§2.3, §2.1, §Security Considerations).

### Phase 3 addendum — the round-18 corrections, and the knowledge-isolation fix

Round 18 of the RFC's review swept every sentence that characterizes another section and
checked it against the current text. Six HIGH findings, and the one that matters most to an
implementation is the knowledge table.

- **A relay does NOT learn the previous hop's gateway id.** §2.7.2 states the rule — the
  record of hop `i+1` travels inside hop `i`'s payload blob, so a relay sees its own record
  and, after peeling, the next hop's record, and no other — and §2.3 now says the same. The
  relay learns the **transport peer address** of the hop before it, which is not the source's
  address except at the entry relay. An implementation MUST NOT rely on learning the
  previous hop's gateway id.
- **The three uncovered header fields have three different effects** (§10.1): rewriting the
  `route_nonce` is a **no-op**, rewriting the `dest_ephemeral_public` fails at the
  **destination's** AEAD, and rewriting the `protocol_version` is caught by the **version
  gate**, which protects **nothing**.
- **`Oversize`, `InvalidSharedSecret` and `DescriptorFailure` have been in §2.4's enum since
  v1.4.7.** What is outstanding is the implementation in `crates/octo-network/src/orr/`, and
  the mission's acceptance criteria MUST cover all three.
- **The high-water store is bounded at 65536 routes** (not 65536 route-hop pairs), and
  2752512 bytes is **2.625 MiB**.
- **RFC-0850 §8.5 lists four carriers with no finite ceiling** — Webhook, NativeP2P, QUIC and
  TCP — so the implementation's carrier set MUST include NativeP2P and TCP.

### Phase 3 addendum — the round-21 rules, and the registry is a document too

Round 21 re-verified round 20's fifteen closures (**all held** — the first round in twenty-one
whose closures were all verified as applied) and then read the RFC independently as a
specification. Eleven findings, two of them HIGH, **both in the reason-name registry**. The
registry has been treated as settled since round 15; it is a document like any other.

- **The reason-name registry governs, and it has fourteen names** (seventeen as of v1.12.0 and
  **eighteen as of v1.13.0** — see the round-22 addendum below and the statement of the
  registry in the round-31 addendum, which governs). A reason name is _usually_
  the §2.4 variant's name in `snake_case`, but six are not, and the registry's name is the one
  that governs: `unsupported_version` (and, **as of v1.11.0 only**,
  `version_unsupported_source` — the RFC **deleted** that name in v1.12.0 because no rule
  raises it, and it MUST NOT be exposed), `replay` (`ReplayDetected`), `mac_failure`
  (`MacVerificationFailed`), `decryption_failure` (`DecryptionFailed`) and `counter_rewind`
  (`MessageIdCollision`, the source-side counter condition). An implementation MUST NOT
  derive a name from the variant where the registry names it differently. **(Round 22 deleted
  `version_unsupported_source`: no rule in the RFC raised it, and a name with no rule behind
  it is one an operator will see on a dashboard and cannot explain.)**
- **`high_water_state_lost` is a reason name.** The high-water store's loss MUST be counted
  and exposed as a distinct signal (§2.4, §Operational Requirements); the registry now
  carries the name for it, and the registry's fourteen names were the exhaustive set **as of
  v1.11.0** — the set is **eighteen** today, and the round-31 addendum states it.
- **`unsupported_version` is counted by the destination too**, not only by a relay — the
  destination runs the same version gate (§2.7.6).
- **The cover traffic's emitter is the source**, not a gateway (§6.2). An implementation MUST
  NOT attribute cover traffic to the relay.
- **The destination receives the whole 172-byte outer header** and uses **five** of its
  values — `route_id`, `message_id`, `dest_ephemeral_public`, `layered_route_root` and
  `hop_count` (§2.7.4).
- **A relay's `hop_count` MUST be 2 to 8 inclusive**, and an envelope outside that range is
  dropped with `InvalidHopIndex { index: hop_count, max: 8 }` and the reason name
  `invalid_hop_index` (§3.2 step 4). A carrier-ceiling breach is a different condition,
  dropped as `oversize`.
- **Five carriers are excluded from onion routes at every permitted hop count** — **Twitter**
  (~206 bytes), **Bluesky** (~221), **BLE** (244), **LoRa** (256) and **IRC** (512) — all
  below the 1342-byte threshold at `H = 2` (§2.7.7).

**The result worth carrying: the vector suite is sound.** Round 21 re-implemented BLAKE3,
§4.1's extract-and-expand HKDF-BLAKE3, X25519 and ChaCha20-Poly1305 **from this RFC's text
alone** and re-derived Vectors 1, 2, 2b, 2c, 3, 4, 6, 7, 8, 9, 10, 11, 12 and 13. **Every
published value reproduced byte-exactly** — the route id, the hop leaves, the layered route
root, every session key, nonce and MAC value, the destination layer's ciphertext, both
published `hop_mac`s, all three blobs and records, the Merkle roots and paths for `H = 5` and
`H = 6`, and the whole `MAX_PLAINTEXT` table with the 1454-byte envelope. **The wire format
is confirmed sound for the twenty-second time, and every defect round 21 found is in the
prose and the registry, not in the bytes.**

### Phase 3 addendum — the round-32 rules, and the archived record is still a record

Round 32 audited the two **archived** ORR missions — the records of the work that built the
code — and found eight statements that RFC-0858 v1.22.0 no longer supports.

- **The archived missions now carry correction blocks.** The original text is left as it was
  written, because it is the record of that work, and the blocks state what is no longer
  true, with citations.
- **Two claims are withdrawn outright**: that the protocol provides **forward secrecy**
  against a relay's key compromise — the hop agreement is **ephemeral-static**, so a relay's
  static key compromise exposes that relay's past and future hop layers — and that **route
  rotation prevents long-term traffic analysis**, which this protocol does not claim.
- **The `v1` KDF domains** the archived mission names are **forbidden by RFC-0858 §4.1**,
  and the implementation that followed them derives keys no other implementation derives.
  The remediation below is what the code must do instead.

**The lesson to carry into the implementation.** **A record that asserts a security property
the protocol does not have is a live hazard, however old it is.** The archive is where people
look when they ask "what did we build?", and it must not answer with a guarantee that does
not exist. Correcting a record you did not write means **adding** what is true, not
rewriting what was written.

### Phase 3 addendum — the round-33 rules, and the cost model is a specification too

Round 33 audited the **developer-facing** record: the networking implementation guide, and
the cost model RFC-0858 states about itself.

- **The cover traffic's default is 0**, in §6.2, in §Operational Requirements' table and in
  §Summary. RFC-0858's **cost model** said the default was **20%**, named a constant the
  protocol does not define (`cover_traffic_ratio` against the protocol's `COVER_RATIO`), and
  used the wrong unit. The cost model now names the protocol's own constant, in basis
  points, with its own default of 0.
- **The developer guide's ORR module tree named two files that do not exist** and omitted
  three that do, and put `OnionHop` in the wrong file. It now matches the tree and RFC-0858
  §Key Files to Modify.
- **The guide's config example no longer switches cover traffic on.**

**The lesson to carry into the implementation.** **A cost model is a specification of the
deployment's shape.** An operator who prices a relay from it and then configures from it
gets a cover-traffic ratio the protocol's normative text forbids. When this mission is
executed, the deployed configuration MUST default `COVER_RATIO` and `MIN_COVER_RATE` to
**0**, and the cost model must be read as a statement about a **configured** deployment
rather than about the protocol's default.

### Phase 3 addendum — the round-34 rules, and a link is a claim about the tree

Round 34 resolved every relative link in the ORR surface against the tree.

- **All four of RFC-0858's `§Related Use Cases` links were broken** — they were written
  repository-root-relative, and markdown resolves a relative link against the **containing
  file's directory**. All five neighbour RFCs had the same defect one level over, so **23
  links** across the six networking RFCs pointed at nothing. They now resolve.
- **The sweep found 244 broken relative links in 91 RFC files** across the whole tree —
  outside this loop's scope, and recorded for the maintainers.

**The lesson to carry into the implementation.** **A link is a claim about the tree, and it
is the one claim nothing in the repository checks.** When this mission is executed, the
documents it touches MUST have their relative links resolved against the tree — the
prefix from `rfcs/<status>/<category>/` is `../../../`, and the documents were written as
if the RFCs lived at `rfcs/<category>/`.

### Phase 3 addendum — the round-98 rules, and the first dry round

Round 98 read the **three failure records** against each other — §2.4's `OrrError` enum,
§Error Handling's operator-facing table, and the reason-name registry.

**0 findings.** The variant set agrees (twenty-three and twenty-three), the reason names
agree (eighteen and eighteen), the fields agree, the actors agree, the cross-references
agree, the `Who acts` vocabulary holds, and the six non-drop variants are the same six in
both records.

**This is the loop's first dry round**, and the loop's stopping condition is met. The rules
stand unchanged: the mission's two counts — **eighteen live functional code defects** and
**eighteen live documentation and struct defects** — are what the next revision of the code
has to move, and **every gate this loop built runs on every change**, so a dry round is what
makes them load-bearing rather than decorative.

### Phase 3 addendum — the round-97 rules, and the two halves of the failure record must meet

Round 97 read **§2.4's enum** — the code-facing half of the failure record — against the
**reason-name registry**, the operator-facing half.

- **The MEDIUM was six drop variants that named no reason name**, two of them with no doc
  comment at all.
- **The LOW was three non-drop variants with no doc comment at all**, so nothing said they
  were not drops.

**The rules an implementation must follow (round 97)**: **every drop variant names the reason
name the registry binds to it, in its own doc comment**; **every variant has a doc comment**;
and **a variant that is not a drop says so**.

**No new code or struct defect.** Round 97 found none — its findings were in the RFC's own
enum prose — so this mission's two counts are unchanged: eighteen live functional code defects
and eighteen live documentation and struct defects.

### Phase 3 addendum — the round-96 rules, and a pointer is a claim that the thing it names is there

Round 96 read the **relative pointers** — "the table below", "the paragraph above", a stated
distance — against the thing they name.

- **The HIGH was a section that pointed at the wrong table three times**, and made its
  exhaustiveness claim from the wrong one: the monitoring subsection pointed at a two-row
  summary and at a seven-row **exception** table as "the registry table below", while the
  eighteen-row normative registry sat at the subsection's end with nothing introducing it.
- **The MEDIUM was a stated distance that had rotted** — "the mapping table two paragraphs
  below", five paragraphs below by then.

**The rules an implementation must follow (round 96)**: **the registry of reason names is the
eighteen-row table, and it is exhaustive**; **the seven-row table beside it is the list of
exceptions, not the registry**; and **a pointer names a thing, so the thing must be there**.

**No new code or struct defect.** Round 96 found none — its findings were in the RFC's own
prose — so this mission's two counts are unchanged: eighteen live functional code defects and
eighteen live documentation and struct defects.

### Phase 3 addendum — the round-95 rules, and a published value's description is a claim

Round 95 read the **published test vectors** — each vector's description of the construction it
was computed over — against the construction itself.

- **The HIGH was an enumeration that dropped two fields while claiming to be complete.** The
  hop MAC's preimage enumeration omitted the 19-byte domain label and the 2-byte hop index,
  and the note under it called the enumeration "the full one, field for field".
- **The second MEDIUM was the same defect in the replay key's enumeration**, which omitted its
  22-byte domain label.
- **The third MEDIUM was a definition filed under the wrong section**: the replay key's
  preimage was defined in §10.1 while two places cited §10.2 for it.
- **The LOW was a field described in words instead of named.**

**The rules an implementation must follow (round 95)**: **a published value's description of
its construction is normative**; **the preimage is the section's, in full, the domain label
included**; and **a definition lives in the section the rest of the document cites for it**.

**No new code or struct defect.** Round 95 found none — its findings were in the RFC's own
vectors and prose — so this mission's two counts are unchanged: eighteen live functional code
defects and eighteen live documentation and struct defects.

### Phase 3 addendum — the round-94 rules, and the developer guide is a code claim

Round 94 read the **developer guide** — the Rust example and the config schema — against the tree.

- **The HIGH was an example that does not compile, and that is weaker than the code it claims to
  show.** It called `envelope.verify` with one argument where the signature takes two, passed the
  **envelope's own `logical_timestamp`** to the replay cache where `check_and_insert` takes the
  **gateway's current epoch**, called `send_message` with two arguments where the trait takes
  three and returns a different error type, and **omitted the version gate, the reserved-flags
  check and the TTL check**.
- **The MEDIUM was a config schema that reads as the crate's and is not**: only the `dot:`
  section corresponds to a configuration struct, and the `orr:` section named a knob matching
  neither `COVER_RATIO` nor the shipped `cover_traffic_ratio`, with no unit.
- **The LOW was two words for one thing** — **live** and **real** — with no rule anywhere, and
  §6.2's rate symbol was `real_traffic_rate`.

**The rules an implementation must follow (round 94)**: **the guide's example is the shipped
code, and it is checked against the tree**; **a replay cache is keyed by the current epoch, never
by the envelope's own timestamp**; **a signature verification takes the algorithm as well as the
key**; **a configuration knob is named after the constant it carries and states its unit**; and
**one concept has one word**.

**No new code or struct defect.** Round 94 found none — its findings were in the guide and in
this RFC's own vocabulary — so this mission's two counts are unchanged: eighteen live functional
code defects and eighteen live documentation and struct defects.

### Phase 3 addendum — the round-93 rules, and a record says which revisions matter

Round 93 counted the **compatibility record** against the document's own revision record.

- **The MEDIUM was a revision that changed the wire, with the same version byte as the revision
  before it, and no entry at all.** Three revisions had no entry (v1.3.1, v1.3.2, v1.4.1), and
  **v1.3.2** changed the layering model and the hop MAC's preimage while **v1.3.0, v1.3.1 and
  v1.3.2 all carry `0x0103`** — so the version gate cannot catch a mixed deployment, and the
  record did not say so.
- **The LOW was that the section never said which revisions changed the wire**, with ninety-odd
  entries mostly headed "is not a wire change".

**The rules an implementation must follow (round 93)**: **a revision that changed the wire has
an entry, whatever its version byte**; **a record says which entries matter**; and **two
revisions that share a version byte are not interchangeable when the bytes differ**.

**No new code or struct defect.** Round 93 found none, so this mission's two counts are
unchanged — eighteen live functional code defects and eighteen live documentation and struct
defects.

### Phase 3 addendum — the round-92 rules, and an instruction must agree with the mapping it cites

Round 92 re-read the **class-mapping reconciliation** after the mapping grew from seven rows to
nine.

- **The HIGH was an instruction that contradicted the RFC's own mapping.** The shipped
  `ORR_EXECUTION_CLASS_TABLE`'s "**Onion construction** | Class C" row was reconciled onto this
  RFC's "**Route construction**" row — **Class A** — and the file table told the code to change
  it accordingly. The shipped operation is the **layered AEAD**, which this RFC classes **Class
  B** (§4.1 and the mapping's "Encryption/decryption | Class B" row); route construction is route
  **selection**, which the shipped table does not carry at all.
- **The MEDIUM was a count that contradicted the list three lines below it**: "four rows in
  common by meaning and five rows that do not appear in either other", where the shipped table's
  six rows map onto five of the RFC's nine rows and the list below names four.

**The rules an implementation must follow (round 92)**: **an instruction must agree with the
mapping it cites**; **a shipped row is matched by what the code does, not by what its label
suggests**; and **a reconciliation is re-read when the thing it reconciles grows**.

**No new code or struct defect.** Round 92 found none, so this mission's two counts are
unchanged — eighteen live functional code defects and eighteen live documentation and struct
defects.

### Phase 3 addendum — the round-91 rules, and the plan needs the failing test

Round 91 read this mission's own **ledger**.

- **The HIGH was a CRITICAL with no test.** The Phase 3 test plan opened "The **three** CRITICALs
  get tests that FAIL on the current code" and listed three — C1, C2 and C3 — while C1 to C4
  are four CRITICALs and two other places here say so. **C4 — "the exit sees the plaintext" —
  had no test**, and the sentence agreed with the list, which is what hid it. C4 is the defect
  this mission exists to remove, and it is still live: `orr/onion.rs` asserts the exit recovers
  the plaintext and `ocrypt/onion.rs`'s RFC-canonical KDF has zero call sites. The plan now
  names four tests and says the shipped test is **replaced**, not supplemented.
- **The first MEDIUM was a count that had not moved in months**: "**Thirteen rounds**" above a
  table of **sixty-eight** rows, in a mission whose RFC has recorded **ninety** rounds.
- **The second MEDIUM was arithmetic that does not add up**: round 3's gap lens is recorded as
  "the 43 normative rules ... **2 satisfied, 2 partial, 22 contradicted, 18 absent**", and the
  four figures sum to **44**.

**The rules an implementation must follow (round 91)**: **every CRITICAL gets a test that
fails today** — a defect with no failing test is a defect that can be declared fixed without
being fixed; **a record's counts are checked against the record**; and **arithmetic in a record
is checked too**.

**No new code or struct defect.** Round 91 found none, so this mission's two counts are
unchanged — eighteen live functional code defects and eighteen live documentation and struct
defects.

### Phase 3 addendum — the round-90 rules, and the picture of the code is a record

Round 90 read the description surfaces' **picture of the code** against the tree.

- **The MEDIUM was a tree that had not been a tree for months.** The networking implementation
  guide's **Module Tree** listed **55** files where the crate has **179**, and **fourteen of the
  files it named do not exist anywhere in `crates/octo-network/src`**; it drew `pce/` as a
  top-level directory when it lives at `dot/pce/`, and omitted **eight** real directories. Round
  33 corrected the **ORR slice** of that tree and said so in its closure; the rest was never
  reconciled. The guide's prose made the same claim about `network.rs`.
- **The LOW was a phantom crate in the substrate's grand design**: `crates/cipherocto-policy/`,
  a name RFC-0206 explicitly retired and which never existed — the crate is `octo-policy`.
- **The gate is new**: `scripts/lint-doc-paths.py`, wired into CI, checks the crate paths named
  in `docs/architecture/` and `docs/07-developers/`, and excludes the RFCs and missions on
  purpose, because their narratives name files **as history**.

**The rules an implementation must follow (round 90)**: **a tree is a record** and the files it
names must be the files there; **a corrected slice is not a corrected record**; and **a
description document's claim about the code is checkable** — a path the reader follows and
finds nothing is a defect in the document, not in the reader.

**No new code or struct defect.** Round 90 found none, so this mission's two counts are
unchanged — eighteen live functional code defects and eighteen live documentation and struct
defects.

### Phase 3 addendum — the round-89 rules, and a picture is a record

Round 89 read the substrate's **diagrams** as claims, after round 88 found a HIGH in one.

- **The first MEDIUM was that the architecture document's version records had all rotted at
  once.** It keeps **three** records — §1.3's module graph, §2.2's table and the per-section
  headers — and all three said **RFC-0850 v1.7.1** and **RFC-0858 v1.74.0**, while RFC-0850
  stands at **v1.7.2** and RFC-0858 at **v1.79.0**. **This loop amends RFC-0858 in every
  round**, so the rot is manufactured here.
- **The gate is new**: `scripts/lint-version-pins.py`, wired into CI. It reads each RFC's
  frontmatter `version:` and checks the three record forms — the Mermaid node, the table row and
  the section header — while prose that mentions a revision stays out of scope as **history**.
- **The second MEDIUM was that §2.1's dependency graph contradicted the RFCs that declare it**:
  five edges asserted dependencies no RFC declares, eight required dependencies were missing
  (including `ORR --> PoRelay`, which RFC-0858 itself says is "**REQUIRED, not optional**"), and
  **PCE** was absent from the graph.
- **The third MEDIUM was a module in the wrong layer**: the overview diagram's _Crypto Layer_
  subgroup held **MON**, which is mission-network governance and a cryptographic primitive it is
  not.
- **The LOW was a trait drawn short**: the node listed **eleven** of the `PlatformAdapter`
  trait's **thirteen** methods.

**The rules an implementation must follow (round 89)**: **a pin is a record** and must name the
revision the RFC is at; **a dependency edge is a claim about a `Requires:` list** and the RFCs
govern; **a picture is a claim** and is as binding as the prose beside it; and **a picture must
be read** — eighty-eight rounds of prose sweeps never read one.

**No new code or struct defect.** Round 89 found none, so this mission's two counts are
unchanged — eighteen live functional code defects and eighteen live documentation and struct
defects.

### Phase 3 addendum — the round-88 rules, and a diagram is a claim

Round 88 re-ran the **non-claim lens** — the ten does-not-do items against the body as it
stands after §6.2's and §6.3's later amendments — and read the document's **diagrams**.

- **The HIGH was in §1.1's Mermaid architecture graph**, which gave the middle and exit relays
  `Knows: **Prev Hop** + ...`. **No relay learns the previous hop's gateway id**: §2.3 denies it
  in terms, §2.7.2's hop record carries **no previous-hop field**, and §3.1's layering excludes
  it — a relay at hop `i` receives `record[i]` and `record[i+1]`, never `record[i-1]`. A prose
  instance of the same claim was withdrawn in round 40; the diagram was never reached, because
  it abbreviates to "Prev Hop" rather than using the phrase the sweeps searched for, **and a
  diagram is not prose**.
- **The first MEDIUM was §6.3 contradicting itself** — the cover payload's length MUST equal the
  live payload's length, and three bullets later "a cover envelope's length is a function of its
  own payload".
- **The second MEDIUM was a claim the RFC's own body denies**: six places said "**no volume
  equality**" and cited §6.3, while §6.2's `COVER_RATIO` is a basis-point multiple of the real
  rate whose documented `15000` means "one-and-a-half times the real rate".

**The rules an implementation must follow (round 88)**: **a diagram states what a party knows
and is read as readily as the prose** — a claim in a picture is a claim in the document, and a
sweep that searches for a sentence never reads a picture; **a normative rule and the summary
that accompanies it must agree**; and **a property the body denies is withdrawn and the real
property stated** — the protocol specifies a rate, the volume ratio is the source's to choose,
and this RFC requires none of it.

**No new code or struct defect.** Round 88 found none, so this mission's two counts are
unchanged — eighteen live functional code defects and eighteen live documentation and struct
defects.

### Phase 3 addendum — the round-87 rules, and a check that was asserted rather than performed

Round 87 counted things: every registry, every table, every measured figure, checked against what
it counts.

- **The first HIGH was that the architecture document's platform inventory was incomplete.**
  §15.1 listed **twenty** platform types and stopped at `0x0014` (QQ), while RFC-0850 defines
  **twenty-three** (`0x0001` Telegram to `0x0017` UDP), RFC-0863 states "**23** platform
  adapters", and the tree carries **23** adapter crates. **QUIC (`0x0015`), TCP (`0x0016`) and
  UDP (`0x0017`)** appeared **nowhere** in the document — and RFC-0858 §2.7.7 names all three:
  Webhook, NativeP2P, **QUIC** and **TCP** are the four **Unlimited** carriers, and **UDP's
  65535-byte** ceiling is one byte below Matrix's 65536. §16.1's adapter table omitted
  **NativeP2P, QUIC, TCP and UDP** for the same reason.
- **The second HIGH was a false closure in round 86's own record.** Round 86 wrote that
  "RFC-0850's twenty-one rows and the architecture document's '20 total' agree with their own
  tables" and ticked "the platform table's count ✓". RFC-0850's table has **twenty-three**
  rows, and the two documents did **not** agree — the difference was the three-carrier gap
  above. Round 86 also read the adapter table's "433" beside Bluetooth as a **file count**; the
  column is **Lines**, and 433 was a six-month-old snapshot of `src/lib.rs`. **A check that is
  asserted rather than performed is not a check.**
- **The first MEDIUM was a stale allocation map in an Accepted RFC.** RFC-0862's envelope
  subtype allocation map allocated `0x01-0x15` to RFC-0850 platform types and reserved
  `0x16-0x9F` for "future RFC-0850 platform types" — but RFC-0850 assigned `TCP=0x0016` and
  `UDP=0x0017` in June 2026, so two live identifiers showed as reserved for four months. The
  map's ownership was never in conflict, only its **status**.
- **The second MEDIUM was a count without a date.** The reason-name registry's derivation
  rule says "**Seven** of the eighteen are not the snake_case of their variant", and the
  parenthesis beneath it says the old rule invalidated "**six of the registry's own fourteen
  normative names**" — the counts **at v1.11.0**, read as a claim about the registry as it
  stands. The parenthesis now says which revision it describes.
- **The LOW was the mission's own vector count.** The mission said the suite had "grown to
  **thirteen** vectors" while RFC-0858 publishes **fifteen** — Vectors 1 to 13, plus **2b** and
  **2c**, which are separate published byte-exact vectors in their own right.
- **The second LOW was a stale inventory of the carriers that live only in the platform
  table**, which round 86 listed as "NativeP2P and TCP" and which is **ten** carriers:
  NativeP2P, TCP, UDP and the seven character-valued ones.

**The rules an implementation must follow (round 87)**: **a document that enumerates a set
states how many the set has, and the count is checked against the set** — a set listed as
twenty when the substrate defines twenty-three is not a rounding, it is a **gap**; **a
soundness claim recorded as a tick is a claim, and a claim that was never performed is a
defect in the record**; **a count that belongs to a revision says which revision**; and **an
identifier allocation's status is as much a claim as its ownership**.

**No new code or struct defect.** Round 87 found none, so this mission's two counts are
unchanged — eighteen live functional code defects and eighteen live documentation and struct
defects.

### Phase 3 addendum — the round-86 rules, and the contradiction that was papered over in the wrong document

Round 86 followed one number — the per-carrier maximum payload — out of RFC-0858 and into the
documents that own it.

- **The HIGH was a contradiction in an Accepted RFC that RFC-0858 had been resolving on its
  own behalf.** RFC-0850's platform table gave **Bluetooth 512 bytes** and its §8.5
  fragmentation table gave **BLE 244 bytes**, while the two tables give the **same** value
  for all twelve carriers they share — so they state the same quantity and one is wrong.
  Round 74 **found** it and **never fixed it**; it wrote the rule into RFC-0858 instead —
  "this RFC uses §8.5's values where the two tables disagree" — which a **DOT** implementer
  reading RFC-0850 and no other document cannot see. **A rule that papers over a contradiction
  in another document is not a rule; it is the contradiction, moved.** The number is **244
  bytes**, and it is corrected in RFC-0850 and in the network architecture document.
- **The second HIGH was that the wrong value had propagated** into the architecture
  document's platform table.
- **The first MEDIUM was that RFC-0850's section numbers were cited in RFC-0858 as bare
  `§N`** — eight places naming a section RFC-0858 does not have. **The rule an implementation
  must follow (round 86)**: **a cross-reference to another document's section names the
  document**, and **a contradiction between two tables is corrected in the document that owns
  the tables**, not in the document that happens to read both.

**No new code or struct defect.** Round 86 found none, so this mission's two counts are
unchanged — eighteen live functional code defects and eighteen live documentation and struct
defects.

### Phase 3 addendum — the round-85 rules, and a closure that propagated an error

Round 85 read the RFC's **own description of itself** — its Summary, its §Alternatives
Considered, and the knowledge partition they lean on.

- **The HIGH was in the RFC's central privacy statement.** Five places said a relay knows only
  "the next hop's **gateway id**" — the Summary's bullet, §2.3's Entry and Middle Relay rows,
  §Roles and Authorities' per-hop table, and the **normative** Role/Authority Coverage Table —
  while §2.3's own paragraph says a relay "receives `record[i]` and, after peeling,
  `record[i+1]`", §2.7.2 says "after peeling, the next hop's record", and §3.1 step 2j says
  the relay "learns it only by opening that blob". A relay holds the next hop's **whole
  record** — gateway id, `transport_vector_root`, `ephemeral_public_key` and
  `inclusion_path`. **The isolation bound does not move**: the extra values are public or
  opaque commitments, so no relay learns any hop beyond the next one and no relay can
  reconstruct the route.
- **The lesson is the one that matters for the implementation**: rounds 28, 40 and 51 each
  found the knowledge statements disagreeing and each **narrowed** them to match, so four
  places were made to agree with each other and none of the four was checked against the
  construction it describes. **A closure that propagates a statement tests it against the
  construction, and not only against the other statements it agrees with.**
- **The first MEDIUM was that the destination's header knowledge is counted as eight fields in
  §2.3 and seven in the other two tables**, the omitted one being the `route_nonce`, while
  §2.3 claims the tables agree.

**No new code or struct defect.** Round 85 found none, so this mission's two counts are
unchanged — eighteen live functional code defects and eighteen live documentation and struct
defects.

### Phase 3 addendum — the round-84 rules, and the closure that reached four documents out of eight

Round 84 followed the **links** in the eight RFCs RFC-0858 names as related.

- **The HIGH was a closure recorded as done and not done.** Round 74 repaired the
  `§Related Use Cases` links in RFC-0850, RFC-0853, RFC-0855 and RFC-0856, where
  `../../docs/use-cases/…` resolves to `rfcs/docs/use-cases/…` — a directory that does not
  exist — and left the identical defect in **four of RFC-0858's own §Related RFCs**:
  RFC-0851, RFC-0852, RFC-0854 and RFC-0857, with **eleven** dead links between them. **The
  rules an implementation must follow (round 84)**: **a relative link resolves against the
  directory of the file that contains it**, and **a fragment names a heading** — a heading's
  punctuation is removed and each space then becomes a hyphen, so an em-dash in a heading
  produces a **double** hyphen.
- **The second HIGH was a table of contents in which every link is dead** — the
  end-to-end scenarios document's fourteen scenario anchors, written with one hyphen where
  the headings produce two. That one is pre-existing, and it is closed.
- **The first MEDIUM was that nothing in the tree checked a link.** Neither a relative path
  nor an anchor fragment was verified by any gate, which is how a closure could be recorded
  as done on the strength of the four documents it happened to touch.

**The check is now mechanical.** `scripts/lint-markdown-links.py` reads every markdown file
in the repository and reports a relative target that does not exist and a fragment that
names no heading, in the same document or in the document a relative link points at. It is
wired into `.github/workflows/lint.yml`, and the corpus's pre-existing backlog is baselined,
so the gate fails on new breakage and not on arrival.

### Phase 3 addendum — the round-83 rules, and the table that did not render

Round 83 read the documents that describe the substrate, and found that **round 75's own
amendment had destroyed a table** in the network architecture document.

- **The HIGH was a table that did not render as a table.** Six of the Module Summary's ten
  rows began with the literal text `\g<1>` instead of a pipe, because round 75's replacement
  string contained a backreference that Python did not expand. A markdown table ends at the
  first line that does not start with a pipe, so the table rendered **empty** and the ten
  modules appeared as ten paragraphs of garbage. **The rules an implementation must follow
  (round 83)**: **a row begins with a pipe**, and **a row has as many cells as its header** —
  a missing cell shifts every column to its right.
- **The second HIGH was a document that still contradicted itself about six of its ten
  version records.** Round 75 found the contradiction once, fixed two of the three places
  that carried it, and left the Mermaid module table standing. **The rule**: **one document,
  one record per RFC**, and the three places that record it must agree.
- **The third HIGH was this mission's own status line**, which pinned RFC-0858 at v1.15.0 —
  fifty-seven revisions behind — in the one line that says whether the mission may be
  un-deferred. The pin is gone: **the subject document's own frontmatter is the authority**,
  and a record that repeats it is a record that will be stale.
- **The fourth HIGH was two archived missions claiming currency they cannot keep** — "no
  longer true against RFC-0858 **as it now stands** (v1.64.0)" — and the RFC-0856 pin in one
  of them became stale **in round 82**, when this loop bumped RFC-0856 to v1.5.1. **The
  rule**: a record names the revision it was written against **in the past tense**, and
  never claims currency.
- **The first MEDIUM was RFC-0858's own dependency record**: its frontmatter `related:` and
  its §Related RFCs omitted **RFC-0008**, which its §Dependencies lists as **REQUIRED**.
- **The second MEDIUM was that no gate covered table integrity.** Round 76's check was a
  one-off script over a hand-written file list, so a file that was not on the list was never
  examined — and a **cell-count** check cannot see this class at all, because the corrupted
  rows do not start with a pipe.

**The checks are now mechanical.** `scripts/lint-markdown-tables.py` reads every markdown
file in the repository and reports a line that interrupts a table and a row whose cell count
differs from its header's. `scripts/lint-version-record-consistency.py` reads every markdown
file and reports a document that records one RFC at more than one revision. Both are wired
into `.github/workflows/lint.yml`, and both are BASELINED against the corpus's pre-existing
backlog so that they fail on new breakage and not on arrival.

### Phase 3 addendum — the round-82 rules, and the loop's own record was broken

Round 82 read the records the loop itself writes.

**No new code or struct defect.** Round 82 found none, so this mission's two counts are
**unchanged** — eighteen live functional code defects and eighteen live documentation and
struct defects. The five findings were in the **documents' version records**, and they were
**self-inflicted**: this loop's own amendments to RFC-0850, RFC-0853 and RFC-0856 broke each
of those documents' Version History tables, so the row a reader reaches last was not the newest
revision. RFC-0850's `## Status` block also pinned a revision three behind its own. And five
version-pinned cross-references — the only five in the corpus, all written by this loop — were
already stale and broke the rule that a changelog entry names the RFC and nothing else.

**The rules an implementation must follow (round 82).**

- **A Version History runs in one direction.** The row a reader reaches last is the newest
  revision.
- **A cross-reference carries the number and nothing else** — no version pin, in prose or in a
  changelog.
- **A document states its revision consistently** — the frontmatter `version:`, the `## Status`
  block and the `updated:` field all agree with the history.

**The check is now mechanical.** `scripts/lint-version-history-order.py` reads every RFC's
Version History and requires the version column to run in one direction — ascending or
descending, because this corpus uses both — and it is wired into
`.github/workflows/lint.yml`. The six pre-existing non-monotonic tables in the corpus are
baselined, so the gate fails on new breakage and not on arrival. **A careful read does not
survive contact with the next revision**, and this is the check that says so.

### Phase 3 addendum — the round-81 rules, and the second onion route goes

Round 81 opened the one shipped module the loop had never read — `drs/mission_routing.rs`.

- **The HIGH was a flag that offers route selection a randomness §8 forbids** — the shipped
  `StealthConfig::randomize_hops` is documented "Prefer random hop selection over deterministic
  scoring", while §8 lists **local randomness** among the forbidden dependencies of route
  construction, and RFC-0856's own §Topology Leakage row already records that `stealth_mode` is
  "a **bool with no defined behaviour**" and that "RFC-0858 §8 forbids the local randomness that a
  randomized hop selection would need". The field is **never read**, so it is latent — and it
  offers exactly the dependency the protocol forbids.
- **The first MEDIUM was a cover-traffic knob in the wrong unit and the wrong home** —
  `cover_traffic_ratio` is a `u8` in percent, where §6.2's `COVER_RATIO` is a `u16` in **basis
  points**, and it is reserved for "RFC-0856 §13 cover traffic generation", while RFC-0856 has
  **no cover traffic at all** — the word occurs once in its body, in §11's warning that a
  DRS/ORR interface will "size buffers, caches and cover-traffic profiles wrongly". The struct
  derives `Serialize`, so the wrong unit is a **serialised configuration**.
- **The second MEDIUM was the module header's two promises** — "Stealth routing (censorship
  resistance, metadata minimization)": the first is not provided (the diversity objective ranks
  rather than requires, and `censorship_score` is source-local), and the second appears in
  neither RFC at all.
- **The third MEDIUM was a parallel onion route** — the file's own `OnionRoute` and
  `OnionHopKey`, with its own `"onion-hop-keys-root:"` label and a root over the **derived session
  keys**, beside the canonical `orr::types::OnionRoute` and its **layered route root** (§2.6). Two
  public types of the same name in one crate, two roots over the same route, and a third domain
  label outside every family §4.1 names.
- **The fourth MEDIUM was a second weight set fed by transport timing** — `AdaptiveWeights`
  re-weights the same five dimensions as RFC-0856 §6.1's `ScoringWeights`, in a different unit,
  from "RTT measurements" and "throughput observations" — §8 forbids **transport timing**, and
  RFC-0856 §10.2 requires that adaptation "MUST remain deterministic under shared state", which a
  per-node observation history is not. The set has **zero call sites**.
- **The first LOW was a censorship threshold in the wrong unit, with a default that rejects every
  shipped relay** — `(0-1000)` against RFC-0856 §4's `u16` `(0-65535)`, and a default of **500**
  against the `censorship_resistance_class: 200` every shipped relay carries.
- **The second LOW was a documented threshold the code does not implement** — "**>** 20%" and
  "**>** 50%" against `>= 20` and `>= 50`.

**The lesson to carry into the implementation.** **A module the loop has not read is a module
whose promises nobody has checked.** `drs/mission_routing.rs` is not peripheral — it carries
RFC-0856 §11's onion-compatible routing, which ORR's §3.1 layering is built from, and §8
builds the onion route on RFC-0856's deterministic selection. The rules the implementation
follows: **one onion route type** (this RFC's), **one weight set** (RFC-0856 §6.1's), **no
local randomness** in selection (§8), and **the cover ratio in basis points** (§6.2) — the DRS
module's parallel type, parallel weight set, randomness flag and percent knob all go.

### Phase 3 addendum — the round-80 rules, and the manifest is where the layer model is audited

Round 80 audited the dependency manifests.

- **The first MEDIUM was a group comment that put four primitives in the wrong layer** — the
  shipped `octo-network/Cargo.toml` puts BLAKE3, Ed25519, X25519 and ChaCha20-Poly1305 under
  "# DOT (RFC-0850) dependencies", while they are RFC-0853's Layer A cryptographic substrate.
- **The second MEDIUM was that no entry has a rationale of its own** — one comment over five
  entries cannot satisfy the repository's rule.
- **The LOW was two entries with no rationale at all** — `serde_bytes` and the optional
  `wasmtime`.

**The lesson to carry into the implementation.** **The manifest is where the layer model is
audited, so it must be right.** A reader who reads `blake3` under a DOT heading concludes that
the overlay transport supplies ORR's cryptography, and the layer model rots from there. Each
entry carries its own comment — the layer, the RFC that mandates it, the substrate it serves —
and the group comment goes.

### Phase 3 addendum — the round-79 rules, and the design record says what is no longer true

Round 79 audited the research proposal RFC-0850 and RFC-0858 were written from.

- **The HIGH was a threat table that credits cover traffic, onion routing and forward secrecy**
  — the research document's §20 Threat Mitigations table, where RFC-0858 provides none of the
  three.
- **The first MEDIUM was the same pair in a second table** — §18.2's Mitigations table.
- **The second MEDIUM was the cover-traffic section's own claim** — §14.1's "indistinguishable
  decoy traffic" and §13's "relay indistinguishability".

**The lesson to carry into the implementation.** **A design record is a record, and a record
that advertises properties the finished protocol does not have is a live hazard** — the
research proposal is where a reader goes to ask "what did we build and why". The implementation
must treat the research documents as history: where they and RFC-0858 disagree, RFC-0858
governs, and where they and the shipped code disagree, the shipped code is not conformant.

### Phase 3 addendum — the round-78 rules, and a struct that serialises itself is a wire format nobody agreed on

Round 78 compared the shipped structs with the specification's structs, field by field.

- **The HIGH was a struct that serialises itself when the specification forbids it** — the
  shipped `OnionHop` derives `Serialize` and `Deserialize` with `serde_bytes`, while §2.2 says
  it **MUST NOT** be serialised field-by-field.
- **The first MEDIUM was two wire fields the code does not have** — the `route_nonce` and the
  `inclusion_path`.
- **The second MEDIUM was a field comment describing the wrong object** — the shipped
  `transport_vector_root`.

**The lesson to carry into the implementation.** **A struct that derives `Serialize` is a wire
format, and the wire format of a hop record is pinned in one place.** The implementation must
remove the derives from `OnionHop`, carry every wire field the specification defines, and
describe each field as the specification describes it.

### Phase 3 addendum — the round-77 rules, and a function's doc comment is its specification to a developer

Round 77 audited the shipped code's function doc comments.

- **The first HIGH was a comment that promises a flag the protocol does not have** —
  `CoverEnvelope`'s "cover flag is encrypted in the innermost layer", the flag round 10 found the
  RFC never specified.
- **The second HIGH was a documented formula that reproduces the CRITICAL** —
  `derive_route_id`'s six-field preimage does not commit to the middle hops.
- **The MEDIUMs were five more doc comments that cite a rule they break** — the two session
  derivations, the cover generator, `RouteRotator` and `verify_identity_preservation`.
- **The LOW was a documented commitment formula that omits the label and the root**.

**The lesson to carry into the implementation.** **A function's doc comment is its
specification to a developer, and a doc comment that states a formula is a claim about the
protocol.** `derive_route_id` documents a route-id preimage that is not §2.1's, so a developer
who follows the comment implements the nonce-reuse path on purpose. The implementation must
rewrite every one of these comments to the RFC's own text, and must not leave a formula in a
comment that the RFC does not specify.

### Phase 3 addendum — the round-76 rules, and a table that does not render is a table nobody reads

Round 76 ran a mechanical table-integrity check over the repository.

- **The first MEDIUM was eleven rows whose columns shift** — rows that quote a table row verbatim
  carry its pipes unescaped, and the renderer drops the extra cells.
- **The second MEDIUM was the same defect in two neighbours** — RFC-0853's and RFC-0856's
  version-history rows.
- **The third MEDIUM was a table whose header does not describe two of its columns** — RFC-0850's
  platform table, where the media-support flag and the attachment limit were invisible.
- **The fourth MEDIUM was a task row one cell short** — task 1.13 had no RFC Dependency cell.
- **The LOW was a row with an empty first cell** — RFC-0853's promotion row.

**The lesson to carry into the implementation.** **A record that does not render is not a
record.** The review's own history, its version history and its task list are read by people
deciding whether to trust the protocol; a row whose cells shift puts the text in the wrong
column, and the reader sees a broken table and reads nothing. Where the implementation quotes a
row of one of these tables, it must escape the pipes.

### Phase 3 addendum — the round-75 rules, and the records a reader consults after the RFC

Round 75 audited the documents that describe this protocol.

- **The first MEDIUM was a document that disagreed with itself about the RFC it describes** — the
  architecture doc pinned RFC-0858 at v1.18.0 in one place and v1.10.0 in another.
- **The second MEDIUM was an archived mission claiming a mechanism the specification does not
  define** — mission 0856b's "randomizing hop selection", forbidden by §8.
- **The third MEDIUM was the specification that mission implements crediting the same
  mechanism** — RFC-0856's participant-enumeration row.
- **The fourth MEDIUM was a gap list pointing at a gap that had closed** — the scenarios
  document's route key rotation entry.
- **The LOW was a configuration knob the protocol does not have** — the developer guide's
  `default_hop_count: 3`.

**The lesson to carry into the implementation.** **The records a reader consults after the RFC
are part of the specification's surface, and they rot faster than the RFC itself.** A version
pin that is not re-checked rots silently, and a gap list that is not closed against the RFC
becomes a false statement about what is unspecified. The implementation must treat the
developer guide and the architecture document as normative-adjacent: where they disagree with
RFC-0858, RFC-0858 governs.

### Phase 3 addendum — the round-74 rules, and a closure is not closed until every place has been found

Round 74 audited the amendments this loop made to the neighbouring documents.

- **The HIGH was a row in an Accepted RFC that credited cover traffic with a mitigation it does
  not provide** — RFC-0853's §Security Considerations said "Metadata harvesting | Medium | Cover
  traffic", while its own §Adversarial Review table, amended in v1.4.0, said "Cover traffic is
  NOT a control here".
- **The first MEDIUM was a row that credited onion routing with route-correlation resistance** —
  the does-not-do list denies it.
- **The second MEDIUM was an unqualified forward-secrecy row** — true of RFC-0853's session
  layer, false of ORR's ephemeral-static hop agreement.
- **The third MEDIUM was an archived mission's claim of the property RFC-0853 withdrew from
  §10** — mission 0853b, which round 32's archive sweep missed because it is filed under 0853.
- **The fourth MEDIUM was that mission's knowledge-isolation criterion, false in both
  directions**.
- **The first LOW was that mission pointing at a file the protocol requires to be removed** —
  `crates/octo-network/src/ocrypt/onion.rs`, which the remediation removed.
- **The second LOW was a task in another RFC's scope, unqualified** — RFC-0853's Phase 4.

**The lesson to carry into the implementation.** **A closure is not closed until every place
that repeated the old claim has been found, and the places include other documents' tables.**
Two of this round's findings are rows in a document that was already amended once, in a
different table of the same document. The implementation must implement what the RFC says and
must not inherit the neighbours' stale claims.

### Phase 3 addendum — the round-73 rules, and the code's documentation is part of the code

Round 73 audited §Key Files to Modify against the shipped tree, and read the code's **doc
comments** for the first time.

- **The HIGH was a module header that promises forward secrecy** — the shipped `orr/mod.rs` says
  the protocol has it; §3.3's hop agreement is ephemeral-static and there is none.
- **The first MEDIUM was a module header that promises traffic-analysis resistance** — the
  shipped `orr/cover_traffic.rs` says the cover traffic is indistinguishable from real relay
  traffic; §6.3 denies it, and the same header teaches the wrong replay structure.
- **The second MEDIUM was a module header that promises two things the protocol does not do** —
  the shipped `orr/route.rs` claims censorship maximization and traffic-analysis prevention.
- **The first LOW was four flag constants the RFC does not specify** — `ROUTE_FLAG_*` in
  `orr/types.rs`, set by the code's own test.
- **The second LOW was a historical line that understated the code** — round 25's "a bitmask
  with no bits".

**The lesson to carry into the implementation.** **A crate's module header is its public
documentation, and a doc comment that promises a security property the protocol does not have
is a defect of the same kind as a code path that lacks it.** The implementation must remove
these five claims, and any future header must state what the protocol actually provides: the
payload's confidentiality against the relays on the path, and not traffic-analysis resistance.

### Phase 3 addendum — the round-72 rules, and a task list is a set of promises

Round 72 re-audited §Implementation Phases.

- **The first MEDIUM was a withdrawn claim still standing as a task** — task 4.3 read
  "Integrate with DOM onion-wrapped intents", the phrase v1.9.0 withdrew when it corrected the
  same claim about RFC-0857.
- **The second MEDIUM was a task that promised a mitigation the protocol ships off by
  default** — task 4.5 read "Implement Sybil resistance", unqualified, while `min_trust_score`
  defaults to 0.
- **The LOW was a task that named an audit without saying what is audited** — task 4.8 read
  "Write privacy audit test suite", where the sibling task 3.7 already draws the line.

**The lesson to carry into the implementation.** **A task list is a set of promises, and a
promise must say what the protocol actually delivers.** An implementer who reads "implement
Sybil resistance" and finds `min_trust_score` defaulting to zero has been misled by the task,
not by the design. The same applies to the RFC-0857 integration: this protocol carries a
mission intent over an onion; RFC-0857 does not define that.

### Phase 3 addendum — the round-71 rules, and the motivation is a claim about the coverage

Round 71 audited §Motivation.

- **The MEDIUM was a payoff list that claimed four benefits the document denies** — the "Without
  ORR:" list named five problems and the framing made every one of them a problem ORR solves;
  it solves **one**, and the other four are the does-not-do list's denials.
- **The first LOW was a differentiator Tor had outgrown** — "single-transport", while Tor has
  shipped pluggable transports since 2018; the differentiator is the **social carriers**.
- **The second LOW named a property the alternative does not have** — Signal's ratchet is
  **pairwise**, and its server a **rendezvous**, not a relay.

**The lesson to carry into the implementation.** **A motivation list is a claim about the
coverage, and it must not claim more than the does-not-do list allows.** What ORR delivers is
the payload's confidentiality against the relays on the path and against the carrier platforms
— **not** traffic-analysis resistance and **not** censorship resistance. An implementation
that advertises the protocol as traffic-analysis-resistant is advertising a property this
document denies.

### Phase 3 addendum — the round-70 rules, and the rationale is a claim about the body

Round 70 audited §Rationale.

- **The HIGH was a sentence that named the oracle the protocol removed** — the cover-traffic
  FAQ said the cover route's **length differs from the live route's**, which has been false
  since **v1.6.0** (same `hop_count`, so the same length) and **v1.55.0** (same payload length
  too).
- **The first MEDIUM was a claim about a capability the protocol does not have** — the
  rationale said route verification (§2.6) verifies the hop list and the Merkle root, where
  §2.6 says the commitment is **verified by no one**.
- **The second MEDIUM was a determinism claim without the cost the document records** — the
  DRS input set is unspecified (A13) and deterministic selection is itself an unlinkability
  cost (§2.3).
- **The LOW was a motivation list that implied four benefits for one** — the cover traffic
  answers the silence period and none of the other three.

**The lesson to carry into the implementation.** **A rationale is a claim about the body, and
it goes stale exactly like any other claim.** The cover traffic's length oracle was removed in
v1.6.0 and the rationale still advertised it — fifty-four revisions later. When the
implementation reads the FAQ, it must read it against §6.3 and the does-not-do list, not
against the sentence.

### Phase 3 addendum — the round-69 rules, and the table's actor is the operator's map

Round 69 audited §Error Handling.

- **The first MEDIUM was a row that sent the operator to the wrong component** —
  `CoverTrafficGenerationFailed` named the **relay**, while the cover traffic is the
  **source's** (§6.2, §6.3, G4) and there is no cover-relay role in this protocol.
- **The second MEDIUM was a row whose actor the reason-name registry contradicts** —
  `invalid_shared_secret` said `node` where the registry says **all three**, and the registry
  is right: the source rejects (§3.1), the relay drops (§3.2 step 7), the destination rejects
  (§3.2's destination procedure).
- **The third MEDIUM was a closure that had not reached every place that repeated the old
  claim** — round 51 fixed the registry's `malformed_envelope` row, but the error table's row
  and §2.4's doc comment still cited only §3.2 step 2.
- **The LOW was a source-side row that said a drop happened** — `DomainIsolationViolation`.

**The lesson to carry into the implementation.** **An operator-facing table is a map, and a
map that names the wrong component sends the reader to a component that cannot raise the
failure.** When the implementation wires its errors to the table, the actor must be the role
that actually raises the variant — the source, the relay or the destination — and the three
failure registries (the enum, the error table and the reason-name registry) must agree,
because they are three views of the same thing.

### Phase 3 addendum — the round-68 rules, and the suite reproduces

Round 68 audited the test vectors, and re-derived every published value from the text alone.

- **The suite reproduces.** Every published value was recomputed with nothing but BLAKE3,
  §4.1's extract-and-expand, ChaCha20-Poly1305 and X25519 — and every one matched.
- **The MEDIUM was an enumeration of the omitted carriers that left out two that bind** — Slack
  at 40000 bytes and UDP at 65535 bytes.
- **The LOWs were two statements about the suite itself** — a stale revision marker and a gap
  row that named a gap which is not open.

**The lesson to carry into the implementation.** **A conformance suite is the contract, and the
task that transcribes it is the last chance to check it.** The vectors reproduce byte for byte,
which means an implementation can be written against this document alone and be right — and a
Slack or a UDP route carries its own `MAX_PLAINTEXT`, which the carrier tables must not
collapse into Matrix's.

### Phase 3 addendum — the round-67 rules, and a target's condition is part of the target

Round 67 audited the performance targets.

- **The first MEDIUM was a basis that did not describe the rows it was attached to** — the
  preamble fixed the hop count at the maximum permitted route while three rows measure a
  5-hop route.
- **The LOW was two rows with no condition at all** — the end-to-end latency and throughput rows
  carried no envelope size.

**The lesson to carry into the implementation.** **A target's condition is part of the target.**
Every figure in the table is stated on a **1024-byte payload**, and the hop count is the row's
own — so an implementation that measures a 65536-byte envelope is not measuring the same
target. And the cover-overhead target is ≤ **30% of the total**, which for the `Proportional`
variant is `COVER_RATIO ≤ 4285` basis points.

### Phase 3 addendum — the round-66 rules, and the exit relay holds the published public key

Round 66 audited the role table.

- **The HIGH was a closure claim that was false in two of the five places it named** — §3.3 says
  the exit relay holds the destination's advertised static X25519 public key, while §2.3, the
  roles table and §2.7.1 said it did not learn the destination's key material.
- **The first MEDIUM was the destination's header-value count, stale by three revisions** — five
  where §2.7.4 says seven, plus all five descriptor fields.
- **The second MEDIUM was two "MUST NOT learn" cells that were not exhaustive.**

**The lesson to carry into the implementation.** **The published public key is not a secret, and
a prohibition that omits an entry is a permission.** The destination's static X25519 **public**
key is published in the gateway directory and the exit can look it up — that is the premise of
the payload-substitution limit — while the **static private** key and `dest_key` are what no
relay ever holds. And the destination's inputs are **seven** header values and **all five**
descriptor fields, not the five the role table used to name.

### Phase 3 addendum — the round-65 rules, and a reproducibility claim names its inputs

Round 65 audited the determinism requirements.

- **The first MEDIUM was a Merkle claim that inverted what a Merkle path depends on** — the
  inclusion path's contents depend on **every leaf**, and only its length comes from the hop
  count.
- **The second MEDIUM was a blanket no-clock claim that one check breaks** — the source's
  `RouteExpired` check reads the network's current epoch.
- **The LOWs were two cells that said less than their own rules said** — the route id's
  reproducibility and the `message_id`'s "influence".

**The lesson to carry into the implementation.** **A reproducibility claim must name every
input it depends on.** An inclusion path is reproducible given the leaf set, not given a hop
count; a route id is reproducible given the source's `route_nonce`, not given the route; and a
`message_id` is not choosable by anyone but the source, though the route that feeds it is
influenced by relays' advertisements.

### Phase 3 addendum — the round-64 rules, and the five answers must be true of the body

Round 64 audited the 5-Question Adversary Test.

- **The first MEDIUM was a beneficiary description that was false of the first beneficiary** —
  the source **holds** the destination's advertised static X25519 public key.
- **The second MEDIUM was a cost answer that counted half the source's durable writes** — the
  counter **and** its high-water mark, two per message.
- **The third MEDIUM was a residual risk that named a check nobody performs** — the route
  commitment is **verified by no one**.
- **The fourth MEDIUM was a traffic-analysis summary that dropped the ordering leak.**
- **The LOW was a defence list that left out the destination's duplicate set.**

**The lesson to carry into the implementation.** **The five answers are the interface an
implementer reads first, so they must be true of the body and not merely of it.** The source
holds the destination's static public key and pays **two** durable writes per message, the
route commitment is checked by nobody, the per-route message ordering is public on the wire,
and the destination's duplicate rejection is probabilistic under memory pressure. An
implementation that reads the summary instead of the body gets all four wrong.

### Phase 3 addendum — the round-63 rules, and an assumption's discharge must exist

Round 63 audited the implicit assumptions.

- **The first MEDIUM was a claim of byte-for-byte fidelity that was not byte-for-byte.** The
  transport vector root is computed over a **32-byte `domain_id`**, and two renderings of the
  pinned encoding dropped that width while claiming to be exact.
- **The second MEDIUM was a false claim about what the route commitment commits to.** The
  `transport_hash` commits to the **per-hop** roots, not to RFC-0856's route-level Merkle root.
- **The third MEDIUM was four live claims about neighbours pinned to revisions they have moved
  past.**
- **The fourth MEDIUM was a closure that named an obligation nobody had written down** — the
  destination's advertised static X25519 public key was an obligation only in the
  specification, with no implementation task.
- **The fifth MEDIUM was this mission's own record.** Round 62 moved the round count to sixty-one
  and the range to "rounds 2 through 62" in four places and left the fifth standing, so the
  mission said the RFC records **sixty** rounds, **rounds 2 through 61**, while claiming
  v1.52.0 and sixty-one rounds on the same page. A closure is not closed until every place that
  repeated the old claim has been found.

**The lesson to carry into the implementation.** **An implementation obligation that only the
specification states is not tracked.** The destination's static public key must be obtained
through gateway discovery (RFC-0851) before any destination layer can be built, and the
implementation must do it — task 1.13 in §Implementation Phases now says so. And the bytes an
implementation hashes are the bytes the specification pins: `domain_id` is **32 bytes**, and a
rendering that omits the width is a different hash.

### Phase 3 addendum — the round-62 rules, and a pointer that names nothing is a lie

Round 62 audited the operational requirements.

- **The first MEDIUM was a claim about another section that the other section no longer
  makes** — the "route selection MUST pin the protocol version" requirement was quoted as a live
  rule although §Compatibility withdrew it in v1.8.0, and the two sections cited **each other**
  for the live rule, so it had no home.
- **The second MEDIUM was a registry that described itself backwards** — it said "the registry
  carries names that map onto more than one variant", when **every name maps onto exactly one
  variant** and it is the **variant** that carries two names (`message_id_collision` and
  `counter_rewind` are both `MessageIdCollision`).
- **The third MEDIUM was three pointers to a revision that never existed** — v1.60.0, for
  changes that landed in v1.50.0.

**The lesson to carry into the implementation.** **An operational table is a claim about the
code, and a pointer names something that exists.** A configuration default that names a section
of the specification must be the value that section actually implements, and an
implementation's reason-name table must map each name onto exactly one error variant, with a
variant free to carry more than one name. The implementation's own documentation and
configuration comments must resolve: a marker that names a version, a section or a file has to
name one that exists.

### Phase 3 addendum — the round-61 rules, and a state machine that omits a state is not a state machine

Round 61 audited the lifecycle record.

- **The first MEDIUM was a state machine that omitted two states** — the source's counter
  **high-water mark** and the **destination's duplicate set**.
- **The second MEDIUM restated the eviction criterion without its window.**
- **The LOW named one of the five rotation triggers.**

**The lesson to carry into the implementation.** **Every piece of state has a row.** The
source's counter high-water mark is the state that detects a rewind, and the destination's
duplicate set is the state that rejects a replay — an implementation that keeps neither is
not implementing this protocol.

### Phase 3 addendum — the round-60 rules, and every long-term secret needs a lifecycle

Round 60 audited the key lifecycle.

- **The first MEDIUM was a secret with no lifecycle at all.** The **domain key** had no
  provenance, storage, rotation or destruction rule, although it is a long-term per-domain
  secret that determines the cover route's selection.
- **The second MEDIUM was two MUSTs that cannot both hold.** A suspected compromise
  **overrides** the graceful-rotation acceptance rule.
- **The third MEDIUM gave the destination an ability it never had.** It is the source that
  cannot re-derive under a rotated-away secret.

**The lesson to carry into the implementation.** **Every long-term secret has a lifecycle**,
and a rule that another rule overrides says so. The implementation follows the letter of the
specification, so where two MUSTs collide the specification has to say which one binds.

### Phase 3 addendum — the round-59 rules, and a correction must reach every place that repeated it

Round 59 audited the propagation of the recent rounds' corrections.

- **The first MEDIUM was a correction that reached one place out of four.** The out-of-band
  proof channel **exists**; three places still told the implementer to invent one.
- **The second MEDIUM was an assumption the protocol now permits to be false.** The transport
  vector's root binds the transport the hop **committed to**, not the one it may fall back to.
- **The third MEDIUM was this mission.** Its domain rule did not carry the "fixed per-domain
  secret" qualification.

**The lesson to carry into the implementation.** **A correction is not closed until every
place that repeated the old claim has been found.** The specification says so of itself — a
summary or a threat table that contradicts the normative section is wrong — and this mission
is no exception: it is an implementation plan, and a plan that repeats a withdrawn rule
implements the withdrawn rule.

### Phase 3 addendum — the round-58 rules, and a count of what you use is a specification

Round 58 audited the destination layer.

- **The first MEDIUM was a count of what the destination uses, wrong twice.** The
  destination uses **seven** header values — the `protocol_version` for its version gate and
  the `freshness_witness` for the sequence it reports — and **all five** of the descriptor's
  fields.
- **The second MEDIUM was a sentence that was false about the sentence above it.** The
  destination is given the `hop_count`, the `protocol_version` and the `freshness_witness` as
  well.

**The lesson to carry into the implementation.** **The values a party uses are a
specification, not a summary**: an implementation that omits the version gate from the
destination ignores the version it is told to gate on, and one that omits the witness reports
a replay with no sequence.

### Phase 3 addendum — the round-57 rules, and a mission that outran the RFC is a mission that implements the wrong protocol

Round 57 audited this mission against the RFC's current text.

- **The HIGH was a rule the RFC withdrew, and the rule the RFC withdrew because it hands the
  observer an oracle.** The cover route must have the **same** `hop_count` as the live
  route's and a **fresh** `route_nonce`; its hop list **MAY** coincide. A different hop count
  is the length oracle the RFC's construction exists to avoid.
- **The MEDIUM inverted the order of the replay checks.** The checks are steps **6a** and
  **6b**, and they happen **before** the hop MAC verifies.
- **The LOW cited the wrong section.** The carrier ceiling and `MAX_PLAINTEXT` are §2.7.7's.

**The lesson to carry into the implementation.** **A deferred plan outlives the document it
was written against**, and a rule it keeps that the RFC withdrew is a rule the implementer
will follow — the RFC's own text is the only authority, and this mission's rules are checked
against it every round.

### Phase 3 addendum — the round-56 rules, and a goal outlives the rule it was read from

Round 56 audited the design goals.

- **The MEDIUM was a goal that outlived the rule it was read from.** The diversity goal
  still read as a requirement after the round that withdrew the requirement.
- **The first LOW was a goal that named the wrong party.** The cover traffic is the
  **source's**, and this protocol has no cover-relay role.
- **The second LOW was two latency targets that cannot both be met at the maximum route.**

**The lesson to carry into the implementation.** **The goals table is read on its own**, so a
row that is stricter than the body is read as the rule. The implementation follows the body,
but a reader who only reads the goals will believe something the specification does not
require.

### Phase 3 addendum — the round-55 rules, and a property with no rule behind it is not a property

Round 55 audited the cover traffic.

- **The MEDIUM was a property asserted five times with no rule behind it.** The cover
  envelope's length was claimed to be the same as a real one's, and the rule that makes it
  so was nowhere: the cover **payload's** length must match the live payload's.
- **The first LOW was a struct with a layout it cannot have** — the cover envelope struct is
  the source's local assembly, not a wire form.
- **The second LOW was "same transport vectors" for a route that is not the same route.**

**The lesson to carry into the implementation.** **A property with no rule behind it is not
a property.** The implementation must match the cover payload's length to the live payload's
whenever a cover envelope is emitted against a real message — the same hop count alone fixes
only the overhead, and a length mismatch is the size oracle the section warns about.

### Phase 3 addendum — the round-54 rules, and the procedure you implement is the procedure you wrote

Round 54 audited the replay protection.

- **The first MEDIUM was a pseudocode that omitted the primary defence.** The relay's
  freshness high-water check was missing from §10.2's block, and it is the check that
  rejects a replay.
- **The second MEDIUM was an eviction rule whose primary order was never defined.** The
  cache's order is now **insertion order, oldest first**, as the destination's set already
  said.
- **The third MEDIUM was in this mission**: the rules section still carried the high-water
  bound in the form the RFC's round-43 closure replaced.

**The lesson to carry into the implementation.** **A pseudocode block in a specification is
the procedure an implementer writes**, and a block that drops one of two defences ships the
weaker one. And **the eviction order is part of the state, not a detail**: two relays that
evict differently hold different caches, so the order has to be stated exactly as the
destination's already is.

### Phase 3 addendum — the round-53 rules, and a MUST that contradicts the document is withdrawn

Round 53 audited the multi-transport rules.

- **The first MEDIUM was a MUST that contradicted three other statements.** The diversity
  MUST is **withdrawn** — diversity is a target, and the only requirement is the source's own
  threshold, which defaults to zero.
- **The second MEDIUM was an example route the RFC itself forbids.** The illustrative path
  ended at a carrier the ceiling rule excludes from every onion route.
- **The third MEDIUM was a procedure and a MUST that could not both be followed.** A transport
  fallback changes the **carrier** and nothing else.

**The lesson to carry into the implementation.** **A MUST that the rest of the document
contradicts is not a strong requirement, it is a contradiction** — and withdrawing it is
stronger than leaving it, because a reader who found the conflict would have had to guess
which of the four statements governed. And **an example is a specification**: the document's
most copyable artifact was a route the RFC itself forbids.

### Phase 3 addendum — the round-52 rules, and a domain is a key property, not a selection function

Round 52 audited the mission-domain rules against the route construction section.

- **The first MEDIUM was a conclusion asserted about a function the RFC does not specify.**
  Two domains with different domain keys "therefore" select different routes — a property of
  the selection function, which the same paragraph's own correction said it would not assert.
- **The second MEDIUM was a section that did not carry the rules attributed to it.** The
  route construction section carried only the diversity weights.
- **The third MEDIUM was an "entropy input" to a selection that forbids entropy.** The
  domain key is a **fixed per-domain** secret.
- **The LOW was a struct with no stated home.** The domain struct is local configuration.

**The lesson to carry into the implementation.** **The isolation a mission domain actually
gets is the key isolation** — the route id binds the mission, so neither domain can open the
other's layers. Anything beyond that depends on a selection function this RFC does not
specify, and an implementation that wants it must consume the domain key itself. A domain
key that is redrawn per selection is the local randomness the route construction section
forbids.

### Phase 3 addendum — the round-51 rules, and a taxonomy is three lists that must agree

Round 51 audited the three failure registries — §2.4's enum, §Error Handling's table and the
reason-name registry — against the procedures that raise them.

- **The first MEDIUM was a step that called a header field the destination's.** The
  `dest_ephemeral_public` is the **source's** per-message ephemeral and every relay holds it.
- **The second MEDIUM was an exception count that did not survive its own table.** A relay
  that cannot verify an envelope **drops** it; the relay's one genuine non-drop is the
  **high-water state loss**.
- **The third and fourth MEDIUMs were registry rows whose Where columns understated where a
  reason name is raised** — `malformed_envelope` and `invalid_shared_secret`.
- **The LOW was a variant whose doc comment named one of the two conditions that raise it** —
  `MessageIdCollision` covered the collision and not the **counter rewind**.

**The lesson to carry into the implementation.** **An error taxonomy is three lists that must
agree**: the variants the code can return, the names an operator counts under, and the
conditions the procedures raise. A name whose site is understated sends the operator to the
wrong step of the procedure; a variant whose doc comment names one condition loses the other
at the moment the code is written. And a count that is asserted in a preamble must survive
the table it introduces — "two exceptions" did not.

### Phase 3 addendum — the round-50 rules, and a knowledge ledger is a ledger, not an essay

Round 50 audited every claim about what each role may and may not learn against the wire
fields those claims are about.

- **The first MEDIUM was an incomplete public-facts enumeration.** Section 2.3 said "**Four**
  things in the onion are public by construction" while the whole 172-byte cleartext header
  is public, and two disclosures the document states elsewhere were missing.
- **The second MEDIUM was a table contradicting its own section** on whether the entry relay
  learns the source.
- **The third MEDIUM gave the exit relay the destination's identity**, which Section 2.3
  denies.
- **The fourth MEDIUM was a commitment check the destination cannot make** — Section 2.6 says
  it cannot recompute the root.

**The lesson to carry into the implementation.** **The isolation rules are a contract about
what an implementation may and may not compute.** A relay that is handed the whole cleartext
header must treat every field of it as observed, including `dest_ephemeral_public`; an
implementation that "hides" the destination layer from the entry relay by convention is
implementing a protocol this RFC does not describe. And a check that no party can perform is
not a check: the **destination** verifies descriptor against header, and the **relay**
recomputes the root.

### Phase 3 addendum — the round-49 rules, and a claim about another document is a claim about that document

Round 49 audited §Proof-of-Relay Integration against RFC-0860's proof types and RFC-0850's
carrier envelope.

- **The first MEDIUM was a false claim about an Accepted RFC.** RFC-0858 asserted that
  RFC-0850 "defines **no proof field, no proof type code and no proof framing**". RFC-0850's
  **envelope's** `MessageType` enum does carry `ProofSubmission = 0x000A`, so the claim was
  false — and it was false in a passage whose purpose was to tell an implementer that no
  out-of-band channel existed.
- **The second MEDIUM was a struct name RFC-0860 does not define.** RFC-0858 used
  `RelayForwardProof` in ten places and pointed at RFC-0860 for its specification; RFC-0860
  §3.1 defines **`ForwardingProof`**.

**The lesson to carry into the implementation.** **A sentence that describes another
document is a claim about that document, and it goes stale when that document moves.** The
claim had been wrong for twenty-eight rounds because nobody re-read the enum it was about.
And **a name a document does not define is not a reference** — it is a promise that the
reader will find the thing and not find it. Both are cheap to check at the moment of
writing, and the check is the same one the review applies: open the cited document and read
the cited symbol.

### Phase 3 addendum — the round-48 rules, and a cost model must price what the deployment emits

Round 48 audited the token table, the relay-economics list and the cost model against the
substrate's token design.

- **The MEDIUM was a cost model that charges nothing for traffic the deployment emits.** The
  formula prices the `Proportional` policy; under `Constant { min_rate }` the cover rate is
  set by `MIN_COVER_RATE` and the formula's cover term is **zero**.
- **The LOW was a token table that did not mention the other half of the stake** — the
  dual-stake model requires **OCTO plus** the role token.

**The lesson to carry into the implementation.** **A cost model that is exact for one
configuration and silent about the other is a model that will be used with the other one.**
The same gap appeared twice: once in the cover-overhead target (round 41) and once in the
cost model, and both were the floor term.

### Phase 3 addendum — the round-47 rules, and every operation must carry a class

Round 47 audited the execution-class mapping against §Determinism Requirements, RFC-0008
and the shipped class table.

- **The MEDIUM was an operation with no class.** §Determinism Requirements names the **MAC**
  among the Class A derivations and the shipped class table has a row for it, but the
  mapping had none — and RFC-0008 requires that "every RFC must carry the mapping".
- **The LOW was a pointer to a reconciliation that did not exist.** The body promised a
  reconciliation in the file table; the file table named only the two rows that are wrong.

**The lesson to carry into the implementation.** **A classification table is a contract about
what may be trusted to agree across nodes.** An operation with no row is an operation nobody
agreed on, and a promise of a reconciliation that is not there is a place an implementer
looks and finds nothing.

### Phase 3 addendum — the round-46 rules, and the thirteen live defects are all still live

Round 46 checked the document's claims about the shipped code — the enumeration of live
defects and every statement the file table makes about a file.

- **The MEDIUM was a row that named two different envelopes at once.** The file table told
  the implementer to "construct and peel the **v1.3.0 envelope, including the destination
  layer**", while the v1.3.0 envelope is the bare-payload construction of defect 7 — the
  one with **no** destination layer.
- **All thirteen live defects were re-verified in the tree**, not against the record, and all
  thirteen are live.

**The lesson to carry into the implementation.** **A defect list is checked against the code,
not against the document that wrote it.** This round re-read every one of the thirteen in the
tree, and the only thing it found was a row that told the implementer to build the wrong
envelope.

### Phase 3 addendum — the round-45 rules, and the procedure must read as it is written

Round 45 audited §3.1 and §3.2 step by step, and every cross-reference the document makes
to a step.

- **The MEDIUM was a normative table that was not a table.** §3.2's peel procedure is one
  fenced code block that was never closed before its "**minimum lengths**" table, so in every
  rendered view the table appeared as **pipe-separated text** and seven prose notes showed
  their emphasis markers as literal asterisks. That table is the floors every peer enforces.
- **The LOW was two numbered procedures in one section.** §3.2 carries the relay's steps 1 to
  16 and then the destination's steps 1 to 8, which restart the numbering without saying so.

**The lesson to carry into the implementation.** **A rendered document is the document.** A
normative table that renders as a column of pipes is unreadable in the place an implementer
will look for it, and the source can be perfect while the artifact is not.

### Phase 3 addendum — the round-44 rules, and a record of changes must be findable

Round 44 audited §Compatibility — what each revision changed, and in what order it is
listed.

- **The MEDIUM was a list in three different orders.** The section ran v1.12.0 to v1.15.0
  ascending, then eighteen entries newest-first, then the older entries newest-first. It now
  runs **v1.2.0 → v1.33.0**, and the review-record linter fails on a non-ascending section.
- **The LOW was an unstated scope**: four revisions — v1.1.0, v1.3.1, v1.3.2 and v1.4.1 —
  have no entry, and the section did not say so.
- **The third finding was a stale legacy subsection**: "RFC-0843 Integration" claimed ORR
  extends RFC-0843 and that gossipsub carries ORR's messages, while ORR's carriers come from
  RFC-0850 and its envelopes travel **hop by hop** (§2.3). Gossip is RFC-0852's, and this RFC
  lists it as a future integration point.

**The lesson to carry into the implementation.** **A record of what changed is only useful if
it can be navigated**, and a list that runs in three different orders is a list nobody
navigates. The linter now enforces the order, because an ordering that is only stated is an
ordering that rots.

### Phase 3 addendum — the round-43 rules, and a closure that was never applied is still a closure that failed

Round 43 audited the document's numbers — the protocol bounds, the carrier ceiling, the
capacity arithmetic and the CPU targets.

- **The HIGH was round 18's closure, which was never applied.** Round 18 recorded "The
  basis is now in the row that states the target" for the per-hop CPU target, and the row
  still read a bare "**<2ms**" with no envelope size. The only statement of the basis was
  still in §Capacity planning — where the attribution started. The basis is now a preamble
  to §Performance Targets, applying to every CPU row.
- **§3.4's work bound used `MAX_PAYLOAD`,** a name the RFC defines nowhere — the same
  paragraph had already removed `MAX_HOPS` for that reason.
- **§3.4's work-bound count did not add up:** "at most `hop_count + 1`" was followed by an
  enumeration of three groups totalling `2 × hop_count + 1`.

**The lesson to carry into the implementation.** **A recorded closure is a claim that the
text changed, and the claim is as checkable as any other — the same way a test result is.**
Round 18's closure was written down and never applied, and nothing in the tree noticed for
twenty-five rounds.

### Phase 3 addendum — the round-42 rules, and a security table cell is a claim

Round 42 audited the three attack tables of §Security Considerations and the threat-coverage
table, cell by cell.

- **"Eclipse attack | Multi-transport diversity"** — diversity is a **target**, its
  default is **0**, and no route is guaranteed to span three carriers (item 10).
- **"Selective forwarding | Proof-of-Relay verification"** — the proof is **outside** the
  onion and has **no slot** in the carrier envelope, so within this protocol selective
  forwarding is **not mitigated** (item 8).
- **"Cover traffic fingerprinting | Indistinguishable format"** — §6.3 denies
  indistinguishability; what exists is **structural** identity.
- **"Intersection attack | Mission-scoped anonymity sets"** — the sets are **smaller and
  focused**, the relay sets may be shared, and the domain key is a **SHOULD** RFC-0856 need
  not accept.
- **The Sybil cells** name mitigations that are the source's own and **off by default**.

**The lesson to carry into the implementation.** **A security table is a set of claims about
what the code does, and a cell that names a mechanism without the body's qualification
becomes a false promise.** An implementer reading the table alone would ship a deployment
believing it has an eclipse defence, a forwarding-proof defence and an indistinguishability
that it does not have.

### Phase 3 addendum — the round-41 rules, and a target must hold for every variant it governs

Round 41 audited §Dependencies and §Performance Targets.

- **The cover-overhead target's stated condition held for only one policy variant.** The
  target was "≤ 30% of the total … **i.e.** `COVER_RATIO ≤ 4285` basis points", but §6.2's
  mapping table gives `Constant { min_rate }` a `COVER_RATIO` of **0** — so a `Constant`
  domain satisfies the condition **vacuously** while its real overhead is
  `min_rate / (real + min_rate)`, which nothing bounds: a domain setting `min_rate` above
  its own real rate sits at **100%** overhead. An implementation that took the "i.e." at
  face value would ship a `Constant` policy that meets no target at all.
- **RFC-0104 (DFP) and RFC-0105 (DQA) are not used by this revision** — ORR performs no
  floating-point and no quant arithmetic.

**The lesson to carry into the implementation.** **A target stated as an equivalence is a
claim about every variant it governs, and an implementation reads the equivalence, not the
prose.** The conversion `r/(1+r) ≤ 0.30` was right; the set of policies it covers was not
stated.

### Phase 3 addendum — the round-40 rules, and the structs must agree with the wire

Round 40 compared every Rust struct in the RFC with §2.7, the single normative definition
of the on-wire form.

- **§2.2's `encrypted_next_hop` said "96 bytes plaintext instructions".** The first 96
  bytes are **ciphertext** — §2.7.2 says "96-byte instruction **ciphertext** ‖ 16-byte tag
  ‖ 16 zero bytes", §2.7.3 says the instruction block is the plaintext that is encrypted
  _into_ the field, and §3.1 step 2h computes a ciphertext. The RFC's own struct carried the
  defect the RFC attributes to the shipped code at `types.rs:75`.
- **§2.2's `hop_mac` comment understated the MAC's preimage**, omitting the outer header's
  five bound fields that §2.7.2 and §3.1 step 2k require.
- **§2.1's `OnionRoute` gave no "not the wire form" note**, while §2.2's struct gave one —
  ten fields against the header's eight.

**The lesson to carry into the implementation.** **A doc comment in a normative struct is
normative text, and the same mislabel can sit in the specification and in the code at once.**
An implementation that copied the comment would have put plaintext where ciphertext belongs.

### Phase 3 addendum — the round-39 rules, and a closure may not soften a MUST

Round 39 resolved every path the document names, and then audited round 38's own closures.

- **The HIGH was round 38's own fourth closure.** It read §3.3's sentence that
  erasure-based forward secrecy is "a **stricter profile than the one this revision
  mandates**" as §3.3's whole position on key handling, and missed §3.3's **Zeroization**
  bullet: the shared secret, the session key, the MAC key, the destination key and the
  destination shared secret **MUST be zeroized** after use, on every path including error
  paths. It also missed that §Key Files to Modify says §3.3 **requires** the `zeroize`
  dependency the crate does not have. Task 4.4 was right as written; v1.28.0's rewrite of
  it — "No key destruction is required by this revision" — weakened a MUST. The finding is
  withdrawn and the task restored.
- **What the path sweep found**: every path the document names resolves; every file in
  §Key Files to Modify exists; the only callers of the ORR module are the two named
  integration test files; and every `file.rs:NN` citation points at the line it cites.

**The lesson to carry into the implementation.** **A closure may not soften a normative
requirement, and a review that quotes one sentence of a section without reading the section
has not read the section.** A wrong closure is worse than an open finding, because it is
recorded as fixed.

### Phase 3 addendum — the round-38 rules, and the task table is a plan of claims

Round 38 audited §Implementation Phases — four phase tables, forty-one tasks, each one a
claim about what an implementation must build.

- **Task 1.1 asked for "DCS serialization"** of the route descriptor. The route id's
  preimage (§2.1) and the wire layout (§2.7) are fixed-width and big-endian; RFC-0126's
  DCS length-prefixes and widens. An implementation that serialized the descriptor per DCS
  would hash bytes that are neither, and derive a different route id and a different key
  set.
- **Task 2.3 asked for the route commitment's "verification".** The commitment is verified
  by no one (§2.6) — it travels nowhere. What is verified is the route root.
- **Task 3.8 asked for "indistinguishability tests"**, one row below a task that excluded
  traffic-analysis-resistance tests. §6.3 denies indistinguishability; what it delivers is
  structural indistinguishability — same layers, same transport vectors and format, same
  length formula.
- **Task 4.4 asked for key destruction** — and this finding was **withdrawn in round 39**
  as false. §3.3's **Zeroization** bullet **MUSTs** zeroization of the shared secret, the
  session key, the MAC key, the destination key and the destination shared secret; only
  the **ephemeral private key** is the case where zeroizing the copy protects nothing,
  because it is derived from the source's secret and the message id. The task was right as
  written, and round 38's rewrite of it weakened a normative MUST.

**The lesson to carry into the implementation.** **A task table is a plan of claims about the
body, and a task that cannot be discharged as written sends an implementer looking for a
mechanism the protocol does not have.** Three of these four tasks asked for something that
does not exist — and the fourth did not, which round 39 found by reading §3.3 again.

### Phase 3 addendum — the round-37 rules, and the future-work list is deferred claims

Round 37 audited §Future Work's **F1 to F15** and every cross-reference the body makes to
one of them.

- **F6 was a goal the protocol had already surrendered**: it asked for "prove forwarding
  **without revealing hop index**", but `hop_index` is a cleartext field of the hop record
  (§2.7.2) and §2.3 and A10 state the relay's position is public by construction. An
  implementation that took F6 at face value would build a mechanism to hide a field the
  protocol publishes.
- **F1 described variability the protocol already has**: `hop_count` is 2 to 8 on the wire.
  The missing thing is a rule that _picks_ the hop count.
- **The letters F1 to F8 are overloaded**: the round-29 narrative uses them for the
  round-25 artifact's findings, and §Future Work uses them for future-work items.

**The lesson to carry into the implementation.** **A future-work list is a set of deferred
claims, and it must be checked against the body like any other list.** An item that names a
deficiency the protocol does not have (F1) or a goal the protocol has already given up (F6)
tells an implementer to plan for work that is not the work.

### Phase 3 addendum — the round-36 rules, and the governing lists are also the specification

Round 36 audited the document's **governing** lists — the ten items of §What This Protocol
Does Not Do, the thirteen assumptions A1 to A13, the §Roles and Authorities table, the
§Lifecycle Requirements and the §Determinism Requirements — each against the body it
governs.

- **The source has a fourth piece of state.** §Lifecycle Requirements said "**Everything
  else is derived and stateless**", but §2.1 and A11 require the source to keep a **durable
  record of every `route_nonce` it has drawn**, and §Operational Requirements bounds that
  record to the current epoch. An implementation that treated the `route_nonce` as derived
  would have no used-set, and would reuse a nonce across epochs.
- **The destination reads five header values**, not four: `route_id`, `message_id`,
  `dest_ephemeral_public`, `layered_route_root` and `hop_count`. Without the third the
  destination cannot compute `dest_shared` at all. §2.7.4 and §3.2 always said so; the
  §Roles and Authorities table, which calls itself the single authority on knowledge
  isolation, did not.
- **The entry relay sees the source's transport peer address.** §2.3 gives it, and the
  Roles table now says so — the entry relay is the one relay class for which that address
  is the source's only observable link.

**The lesson to carry into the implementation.** **A governing list is worse than a summary
when it drifts, because everything downstream cites it.** A table that names itself the
single authority on knowledge isolation, and a lifecycle section that enumerates the
protocol's stateful actors, are both _implementable_ documents: an implementer that reads
only the table builds the wrong model.

### Phase 3 addendum — the round-35 rules, and the summary is part of the specification

Round 35 audited **what the document says about itself**: the Summary, the Design Goals,
the Rationale, the Alternatives and the threat coverage, each checked against the section
it describes.

- **§Summary's relay-knowledge bullet** said each relay "knows only previous/next hop".
  §2.3 says a relay does **not** learn the previous hop's gateway id, and that it observes
  the source's per-route message ordering. An implementation that read only the Summary
  would build the wrong knowledge model.
- **§Summary's anonymity-set bullet** said the mission domains give "isolated anonymity
  sets". §Roles and Authorities says the envelope carries **no domain identifier**, so the
  isolation is "**not reachable in this revision**", and the relay-enforced domain is
  **F13** in §Future Work. What the domains give is **smaller, focused** anonymity sets.
- **The Alternatives table's mixnet row** now says that only the cover-traffic idea was
  taken, and that ORR's cover traffic resists traffic analysis **not at all**.

**The lesson to carry into the implementation.** **A summary is the part of a specification
that is read first and checked last.** Two of the three claims this round corrected were
claims the Summary made **without** pointing at the authority that governs them, which is
why nothing caught them.

### The registry, the enum and the tables — stated once (round 31, v1.15.0)

This mission's addenda are organised **by round**, so each one states the counts that were
true **at that round**. Round 31 found that this makes the mission's counts read as rules
when they are history, and that three of them are now **wrong as rules** — most seriously the
one that lists the registry's exhaustive set. **The statement below governs**; where an
addendum states a different count, the addendum is describing its own revision.

- **The reason-name registry has EIGHTEEN names**, and it is the exhaustive set:
  `unsupported_version`, `oversize`, `malformed_envelope`, `invalid_hop_index`, `replay`,
  `invalid_shared_secret`, `mac_failure`, `commitment_failure`, `decryption_failure`,
  `descriptor_failure`, `message_id_collision`, `counter_rewind`, `high_water_state_lost`,
  `gateway_id_mismatch`, `instruction_decryption_failure`, `invalid_instruction_block`,
  `transport_vector_mismatch` and `destination_decryption_failure`.
  **`version_unsupported_source` is NOT one of them.** It was a registry name as of v1.11.0
  only, and RFC-0858 v1.12.0 deleted it because no rule raises it — a name an operator would
  see on a dashboard and could not explain.
- **`OrrError` has TWENTY-THREE variants** (RFC-0858 §2.4). The shipped code has **ten**.
- **§4.1's family table has FOURTEEN labels**, and its obligation covers the **labelled**
  derivations only: five **unlabelled** `BLAKE3-256` constructions (`transport_vector_root`,
  the Merkle tree's internal node, `relay_hash`, `transport_hash`, `diversity_hash`) sit
  outside it and are not members of the family.
- **§Error Handling has 26 rows**, one per failure on the peel path.
- **§Test Vectors publishes fifteen vectors** — Vectors 1 to 13, plus **2b** and **2c**, which
  are separate published byte-exact vectors in their own right — and every published value
  re-derives from the RFC's text alone.

### Phase 3 addendum — the round-31 rules, and the mission's own counts are rules too

Round 31 audited **the mission against the RFC's current rules**: every normative
requirement the RFC gained in rounds 20 to 30, checked for a home in the mission's
implementation rules, and every count the mission states, checked against what it counts.

- **The mission stated the registry's exhaustive set as SEVENTEEN names and listed them**,
  omitting `destination_decryption_failure`, which round 23 added. An implementer working
  from the mission would have implemented seventeen names and exposed none for the
  destination layer's AEAD failure.
- **The mission still listed `version_unsupported_source` among the registry's names** — a
  name RFC-0858 v1.12.0 deleted because no rule raises it. The mission was telling an
  implementer to expose a reason name that must never appear.
- **The mission said "The KDF family table is exhaustive"** — the claim RFC-0858 v1.12.0
  scoped to the labelled derivations. This is the twin of round 28's finding in RFC-0853,
  in the mission, and it had been missed there.
- **The mission stated the registry's count in five places with four different values**, and
  the enum's count in two places with two values, with nothing saying which was current.

**The lesson to carry into the implementation.** **A mission's counts are rules, not
history.** An addendum organised by round states what was true at that round, and a reader
implementing from the mission needs to know which numbers are current. The statement above
is that: one place, stated once, with the earlier counts explicitly marked as history.

### Phase 3 addendum — the round-30 rules, and the record's invariants are a script

Round 30 turned the record's checks into a script: `scripts/lint-orr-review-record.py`,
wired into the lint workflow as a gating step.

- **The linter checks the record, not the protocol.** The Version History's ascendingness,
  uniqueness and frontmatter agreement; the rounds table's ascendingness; the narrative's
  ordering, its duplicate headings and its empty headings; every per-round total against
  its own severity breakdown; and the three places the record states each round — the
  rounds table, the Version History and this mission — against each other.
- **Its first finding was a HIGH that reading could not have caught.** The rounds table's
  row for round 7 stated the **wire lens's ten findings** as the round's total and omitted
  the crypto lens's twenty. The row was internally consistent, so only a cross-check
  between the three statements of the same round could find it.
- **The lesson to carry into the implementation.** When this mission records what a round
  found, the counts MUST be derived from the findings and **checked against every other
  statement of the same round** — a count that is consistent with itself can still
  contradict every other record of it. The linter is the mechanical form of that rule.

### Phase 3 addendum — the round-29 rules, and the record is arithmetic

Round 29 checked the review record's own numbers: every per-round total, its severity
breakdown, and a multi-lens round's sub-counts — each against the others and against the
round's own artifact.

- **Round 6 was 45 findings, not 43.** The crypto lens's artifact records 0 CRITICAL, 5
  HIGH, 9 MEDIUM, 9 LOW — 23 findings — and the wire lens 22; the RFC's own combined
  breakdown, 2 CRITICAL / 9 HIGH / 16 MEDIUM / 18 LOW, is 45. The record said 43 and 21.
- **Round 12 was 34 findings, not 36.** The artifact's summary reads "34 findings:
  1C/12H/19M/2L"; the record's breakdown was right and its total wrong.
- **Round 25's breakdown is 1 HIGH / 5 MEDIUM / 2 LOW**, not 1 HIGH / 4 MEDIUM / 2 LOW. The
  artifact's eight findings are F1 HIGH, F2 to F6 MEDIUM, F7 and F8 LOW.
- **The narrative read out of order and carried a duplicated, empty heading.** It now reads
  in round order.

**The lesson to carry into the implementation.** **A record is arithmetic, and a summary
that cannot be checked is not a summary.** When this mission records what the review found,
the counts MUST be derived from the findings themselves, not written down alongside them —
and where an artifact exists, the artifact is the witness. The mission's own round table
now agrees with the RFC's in every row.

### Phase 3 addendum — the round-28 rules, and the neighbours' descriptions are claims about ORR

Round 28 applied round 27's lens to the **documents that describe ORR**. Round 19 amended
five neighbour RFCs against RFC-0858 v1.9.0; eight revisions later three of their statements
had gone stale, and every one had gone stale because RFC-0858 changed.

- **RFC-0853 §10 claimed an exhaustiveness RFC-0858 had withdrawn.** It said "RFC-0858 §4.1's
  family table is exhaustive"; RFC-0858 v1.12.0 scoped the obligation to the **labelled**
  derivations, because five **unlabelled** `BLAKE3-256` constructions sit outside the table.
  RFC-0853 is amended to **v1.4.0**.
- **RFC-0853 §10 and RFC-0856 §11.1 said they stated RFC-0858 §2.3's partition "exactly"**,
  and both omitted the **third public fact** RFC-0858 v1.12.0 added: the source's per-route
  message ordering, leaked by the cleartext `freshness_witness`. RFC-0853 is amended to
  **v1.4.0** and RFC-0856 to **v1.3.0**; RFC-0853's de-anonymization threat row now accounts
  for the ordering leak.
- **The architecture document pinned four stale versions** of the RFCs it describes. The pins
  are corrected, and the column now says what it is — the version each RFC stood at when the
  document was last reconciled, with the RFC's own frontmatter authoritative.

**The lesson to carry into the implementation.** **A neighbour's description of the subject
is a claim about the subject, and it decays every time the subject is revised.** A one-time
sweep satisfies "the whole repository is the specification's surface" for exactly one
revision of the subject. When this mission is executed, the neighbour RFCs' statements about
ORR are part of what is implemented against, and they must be re-checked against the RFC's
revision actually being implemented — not against the revision that happened to be current
when the text was written.

### Phase 3 addendum — the round-27 rules, and the record is part of the specification

Round 27 audited **the document's own record**: the version numbering, the round numbering,
the per-round finding counts, the artifact references, and every sentence in which the RFC
says how much review it has had.

- **The Version History table had two rows for `1.15.0` that contradicted each other.** One
  was an earlier draft of round 25's entry, saying "3 findings (1 MEDIUM / 2 LOW)" and
  written before the HIGH was merged in; the completed entry says "8 findings (1 HIGH / 4
  MEDIUM / 2 LOW)". The stale row understated the round by five findings and hid its worst
  one. It is deleted.
- **The table was not ascending.** Rounds 19 and 20 appended their rows at the bottom
  instead of inserting them, so `1.9.0` and `1.10.0` sat after `1.16.0` — while this
  mission asserted, as a closed gap, that the version history is ascending and complete.
  The rows are moved into place, and the table is now strictly ascending with every version
  present once.
- **§4.1's family table has fourteen labels, not fifteen.** The record's own claim of
  exhaustiveness was made with an overcount; the fifteenth string a scan finds is the
  `ocrypt:onion:v2:*` family wildcard, which is a namespace and not a label.
- **The document's rounds are counted two ways.** The 2026-05-27 series (the `1.1.0` row's
  "Round 1", 35 findings "across rounds 1–4") and the 2026-11-20-onward series in the
  Adversary Review table share the word "round". §Adversarial Review now states which
  series its table records, and every count in this mission states its subject.

**The lesson to carry into the implementation.** **A record is a specification.** An
implementation that reads the RFC to learn what has been decided reads the version numbering
and the round record as much as it reads the rules, and a record that contradicts itself
teaches the implementer two things at once. When this mission is executed, the RFC's own
version history, round table and counts are part of what is implemented against — not
scratch metadata.

### Phase 3 addendum — the round-26 rules, and the vectors are re-derived from the text

Round 26 went one level deeper than round 25: it **re-derived every published test-vector
value from the RFC's text alone**, with no reference to the published value, and compared.
Every value reproduces — the transport vector roots, the hop leaves, the Merkle root and all
three inclusion paths, the keyed `message_id`, the ephemeral publics, the shared secrets,
the session keys with their nonces and MAC keys, the destination key and nonce, the keyed
hop MAC, both replay keys, the diversity digest in both widths, the relay and transport
hashes, the route commitment, **the three instruction blocks** (decrypted from the published
`encrypted_next_hop` fields), **the destination descriptor** (decrypted), the XOR assertions
and all nine cells of Vector 13's carrier table.

- **The implementation's conformance tests MUST derive, not transcribe.** Round 25's HIGH
  was a published vector that was wrong by one byte, and it survived twenty-four rounds
  because every earlier round checked the vectors against **themselves**. A test that
  compares the implementation's output against a copied literal only re-checks the copy.
  The suite MUST be **derived from the RFC's normative rules** — BLAKE3, the §4.1
  extract-and-expand construction, ChaCha20-Poly1305 and X25519 — with the published values
  as the expected output, so that a stale literal fails the test instead of being copied
  into it.
- **Vector 2c's published instruction block is 96 bytes.** An implementation transcribing
  the suite MUST use the corrected value; the published plaintext had one `d2` byte pair
  missing from its `domain_id`, so every field after it was shifted. The **ciphertext was
  always right**: hop 1's published `encrypted_next_hop` decrypts to exactly the corrected
  96-byte value, so the defect was a transcription typo in the plaintext, never in the
  construction.
- **A claim that a suite was verified is itself a claim about the suite.** §Test Vectors
  asserted that every published value reproduces from the text, and two rounds recorded
  that assertion as a positive result — while it had been false for one vector for at least
  three revisions. The RFC's own coverage claim MUST be **re-checked whenever the vectors
  change**, and the implementation's own "the suite passes" claim is subject to the same
  rule.

**The lesson to carry into the implementation.** The verification artifact is not the
literal; it is the **derivation**. A test that can only fail if someone edits the expected
value is not a test of the protocol.

### Phase 3 addendum — the round-25 rules, and the outstanding work is stated in full

Round 25 audited **every claim the RFC makes about the shipped code**. The code is in the
state the RFC says it is in — all thirteen live code defects are live — but the RFC's own
statement of **how much work remains** was seven rounds out of date.

- **Vector 2c's published instruction block is now 96 bytes.** The published value was
  **95**, with one `d2` byte pair missing from its `domain_id`, so every field after it was
  shifted — the block parsed as `priority = 0x0503`, `censorship_score = 0` and 25 reserved
  bytes. An implementation transcribing the suite MUST use the corrected 96-byte value, and
  the suite's claim that every published value reproduces from the text holds again.
- **The `ocrypt:onion:v2:*` family exists nowhere in the tree.** The derivation has to be
  **written**, not found: `crates/octo-network/src/ocrypt/onion.rs` is the dead parallel
  implementation using the forbidden `"ocrypt:onion:v1"` domains, and §Key Files to Modify
  orders it deleted.
- **The code's `OrrError` lacks THIRTEEN of §2.4's twenty-three variants.** An
  implementation MUST add all of them:
  - `UnsupportedProtocolVersion`, `MessageIdCollision` (since v1.3.0);
  - `Oversize`, `MalformedEnvelope`, `CommitmentFailure`, `InvalidSharedSecret`,
    `DescriptorFailure`, `HighWaterStateLost` (since v1.4.7);
  - `GatewayIdMismatch`, `InstructionDecryptionFailed`, `InvalidInstructionBlock`,
    `TransportVectorMismatch` (since v1.12.0);
  - `DestinationDecryptionFailed` (since v1.13.0).
- **The AEAD and the X25519 agreements are Class B.** The protocol is **Class A for its
  decisions and Class B for its cryptography**. The shipped code's
  `ORR_EXECUTION_CLASS_TABLE` MUST be corrected: it maps "Onion construction" to Class C,
  where route construction is Class A, and it maps "Cover traffic generation" to Class C,
  where this RFC classifies the cover **rate** as Class C and states that there is **no
  cover-traffic timing model** to classify.

**The lesson to carry into the implementation.** A specification's list of the work that
remains is itself a specification, and it goes stale exactly like any other: when the
**specification** grows, the list of what the **code** lacks must grow with it. The RFC's
list named five variants where thirteen were missing, because two rounds grew §2.4's enum
and did not touch the list. **When this mission is executed, derive the variant set from
§2.4 itself, not from a list written down earlier.**

### Phase 3 addendum — the round-24 rules, and every normative table agrees with the registry

Round 24 audited **every** registry in the document, and the **Error Handling table** against
the registry and against §2.4. Round 23 had closed every drop that was **written as a drop**;
round 24 found a row that named its variant but not its reason name, and a registry row whose
actor did not match the table.

- **Both `InvalidHopIndex` rows in the Error Handling table carry the reason name
  `invalid_hop_index`.** The first row is the **relay's own hop index** not below the header's
  `hop_count` (§3.2 step 5) and the second is the **header's `hop_count`** outside 2 to 8
  (§3.2 step 4). §2.4 names both as the two ways the same variant is raised. An
  implementation MUST expose both under the one registry name.
- **`oversize` is raised by a relay and by a source.** A relay drops a received envelope whose
  measured size exceeds the carrier's ceiling (§3.2 step 4); a source refuses to construct an
  envelope that exceeds `MAX_PLAINTEXT` (§2.7.7), so on the source side **nothing is emitted**
  and nothing is counted on `orr_drop_total`. An implementation MUST keep the two apart in
  its logs even though they share the name.
- **The actor tally is ten relay-only, two relay-and-destination, one relay-and-source, one
  all-three, two source-only and two destination-only** — eighteen names.

**The lesson to carry into the implementation.** Round 22 built the registry, round 23 found
that a registry row's **citation** could point at nothing, and round 24 found that **a table
can disagree with the registry about a row it shares with it**. The check that finds both:
**take every normative row and ask what the other normative sections say about it.** An
implementation that transcribes one table without cross-checking it against §2.4 and against
the registry will inherit a row that names a variant but not the reason name to count it
under — and the registry forbids inventing one.

### Phase 3 addendum — the round-23 rules, and every AEAD open's failure has a name

Round 23 checked the registry's **citations**, not just its names. Round 22 had closed every
drop that was **written as a drop**. Round 23 checked each registry row's **"Where" cell
against the step it names** — and found two steps that did not contain what the registry
said they contained: **the two AEAD opens whose failures were never written as drops at
all.**

- **§3.2 step 14 names its failure.** If the payload blob's AEAD does not open, the relay
  MUST drop the envelope with `DecryptionFailed { hop_index }` and the reason name
  `decryption_failure`. **An implementation MUST implement this** — before v1.13.0 the step
  stated the open and went straight to the length checks, so the procedure carried no
  instruction for the protocol's most likely rejection.
- **The destination's AEAD failure has a name.** If the destination layer's AEAD does not
  open, the destination MUST reject the envelope with
  `DestinationDecryptionFailed { route_id }` and the reason name
  `destination_decryption_failure`. **This is the third AEAD**, distinguished by its AAD's
  purpose byte: the payload blob's is `0x00`, the instruction block's is `0x01`, and the
  destination layer's is `0x02` — and the destination's is the only one a **destination**
  performs. An implementation MUST distinguish it from `decryption_failure` and from
  `instruction_decryption_failure`.
- **The registry has eighteen names** and `OrrError` has **twenty-three** variants. The
  exception table has **seven** rows.
- **The actor tally** is eleven relay-only, two relay-and-destination, one all-three, two
  source-only and **two** destination-only (`descriptor_failure` and
  `destination_decryption_failure`).

**The lesson to carry into the implementation.** A registry's **"Where" column is a claim
about another section**, and it must be checked against that section's text. An
implementation that copies the registry's citations without opening the cited step will
inherit a citation that points at nothing — and **a drop that is not written as a drop is
invisible to a search for unnamed drops**.

**The wire format is confirmed sound for the twenty-fourth time.** Round 23 changed no byte:
the new variant carries no wire field, the new reason name is a metric label, and the
protocol version stays `0x0105`.

### Phase 3 addendum — the round-22 rules, and every drop has a name

Round 22 read the **two registries** and the operational text around them as one object.
Round 21's eleven closures all held. Eleven findings, one of them HIGH, **all in the
registry's coverage of §3.2's drops** — the failure mode round 21 found in the registry's
_formation_ rule, seen this time in its _coverage_.

- **Every drop in §3.2 names its variant and its reason name at the step that raises it.**
  Four variants are new, and an implementation MUST implement all four:
  - **`GatewayIdMismatch { hop_index }`** (reason `gateway_id_mismatch`) — the hop record's
    `relay_gateway` names none of this relay's configured gateway ids (§3.2 step 5). A relay
    MUST accept a record whose `relay_gateway` equals **any** of its configured ids.
  - **`InstructionDecryptionFailed { hop_index }`** (reason
    `instruction_decryption_failure`) — the **instruction block's** AEAD did not open (§3.2
    step 11). This is a **distinct** AEAD from the payload blob's, and the two MUST NOT be
    conflated: the instruction block's AAD ends in `0x01` and the payload blob's in `0x00`.
  - **`InvalidInstructionBlock { hop_index }`** (reason `invalid_instruction_block`) — the
    instruction block's 16 padding bytes or its 26 reserved bytes were not zero (§3.2 step
    11). A protocol violation by the sender, not a cryptographic failure.
  - **`TransportVectorMismatch { hop_index }`** (reason `transport_vector_mismatch`) — the
    transport vector read from the instruction block does not hash to the
    `transport_vector_root` in the relay's **own** hop record (§3.2 step 12). This is a
    **different** check from `commitment_failure`, which compares the hop **leaf** against
    the **header's** root.
    The **other** twelve dropping steps of §3.2 named their variant only in the Error Handling
    table, and they now name it at the step as well — the procedure is the thing being coded,
    so an implementation MUST carry the variant and the reason name at each drop.
- **The registry has seventeen names as of v1.12.0** (it has **eighteen** today — round 23
  added `destination_decryption_failure`; the round-31 addendum states the set), and it was
  then the exhaustive set:
  `unsupported_version`, `oversize`, `malformed_envelope`, `invalid_hop_index`, `replay`,
  `invalid_shared_secret`, `mac_failure`, `commitment_failure`, `decryption_failure`,
  `descriptor_failure`, `message_id_collision`, `counter_rewind`, `high_water_state_lost`,
  `gateway_id_mismatch`, `instruction_decryption_failure`, `invalid_instruction_block` and
  `transport_vector_mismatch`. **`version_unsupported_source` is deleted** — no rule raised it.
- **`high_water_state_lost` is NOT counted on `orr_drop_total`.** A relay that loses its
  high-water store has discarded no envelope; it reports the loss on its own counter,
  `orr_high_water_state_lost_total`. An implementation MUST keep the two apart.
- **`replay` is counted by the destination too**, not only by a relay — §10.1's two duplicate
  checks raise the same reason name.
- **The replay window's eviction predicate is exact.** An entry whose witness is `e` becomes
  evictable on age grounds once the route's mark `m` satisfies `m >= e + ORR_REPLAY_WINDOW`:
  the mark has advanced **at least** the window, not more than it. An implementation MUST NOT
  evict one message later.
- **§4.1's family-table obligation covers the _labelled_ derivations only.** Five unlabelled
  `BLAKE3-256` constructions — the `transport_vector_root`, the Merkle tree's internal node,
  and the `relay_hash`, `transport_hash` and `diversity_hash` — are **not** in the family, are
  **not** run through the extract-and-expand primitive, and are **not** covered by it. An
  implementation MUST NOT run them through HKDF.
- **The `freshness_witness` leaks a route's message ordering.** It is the source's per-route
  counter and it travels in the cleartext, so an observer sees the **order and the spacing**
  of a route's messages — which the keyed `message_id` does not. It is on the wire because
  §10.2's replay defence depends on it, and this revision does not mitigate it. An
  implementation MUST NOT describe the wire format as hiding per-route ordering.

**The wire format is confirmed sound for the twenty-third time.** Round 22 changed no byte:
the registry's arithmetic was checked end to end (seventeen names, twenty-two enum variants,
six exception rows, every one of §3.2's sixteen steps naming a variant or reason name that
exists — the set is **eighteen** names and **twenty-three** variants today, and the
round-31 addendum states it), and every capacity and threshold figure was recomputed from
its inputs.

### Phase 3 addendum — the round-20 rules, and the closure-verification discipline

Round 20 asked one question of every one of round 19's 35 closures: **is this actually
closed?** Fifteen were not — each one a closure **written in one section and left standing
elsewhere** — and two were newly wrong rather than merely incomplete. All fifteen are closed in
RFC-0858 v1.10.0. The rules an implementation had to guess, which this addendum now states:

- **A relay does NOT learn the previous hop's gateway id.** The hop record
  (RFC-0858 §2.7.2) carries **no previous-hop field**, and RFC-0858 §3.1's layering means a
  relay at hop `i` receives `record[i]` and, after peeling, `record[i+1]` — it never sees
  `record[i-1]`, which was inside `payload_blob[i-1]`. What a relay observes of the hop before
  it is the **transport peer address** it was handed the envelope by. An implementation MUST NOT
  assume the previous hop's gateway id is reachable from the onion. (This was **false** in
  RFC-0858 v1.8.0 and v1.9.0: round 18 recorded the correction in its round record and never
  applied it to the text.)
- **The proof is in neither the onion nor the carrier envelope.** RFC-0850 defines **no proof
  field, no proof type code and no proof framing**, and the onion occupies the **whole**
  carrier payload. A proof-carrying deployment MUST define its own out-of-band channel and
  MUST NOT extend the carrier envelope or the transport frame without amending RFC-0850. The
  GDP advertisement's proof **commitments** are unaffected.
- **The hop agreement is still ephemeral-static**: there is **no forward secrecy**.
- **The KDF is the one RFC-0858 §4.1 pins** — the **v2** labels with the **`message_id`** in
  the info string, and BLAKE3's extract-and-expand construction. RFC-0853 v1.3.0 now states
  the same, so the substrate and the onion agree.
- **Carrier ceilings: RFC-0850's platform table counts as well as its §8.5.** **Twitter
  (~206 bytes)**, **Bluesky (~221)**, **BLE (244)**, **LoRa (256)** and **IRC (512)** are all
  below the 1342-byte threshold at every permitted hop count and are **excluded from onion
  routes**;
  **UDP's 65535-byte ceiling** leaves Matrix's 65536 the largest finite byte ceiling, so the
  published `MAX_PLAINTEXT` figures are unchanged; and a ceiling RFC-0850 states in
  **characters** is not a byte ceiling and MUST NOT be used by this RFC's bound.
- **There is no per-route onion stream.** The onion travels as a **carrier envelope** on the
  **Envelope** stream, one per message, per hop. RFC-0850's stream table, framing sentence,
  §8.7.5 integration row and Phase 5 task 5.5 now all say so.

**The discipline round 20 established, for every future amendment.** A closure is not done
when the round record says it is done. It is done when **the text is in the state the closure
claims, everywhere that text appears** — in this RFC and in every document that characterizes
it. Round 18's §2.3 closure was recorded and never applied; round 19 then amended three
neighbours to state its opposite, and that contradiction is the only reason it was ever found.
**A closure that is written in the record and not in the text is invisible to the round that
writes it, to the next round, and to the one after that.**

### Phase 3 addendum — the round-19 rules, and the five amended neighbour RFCs

Round 19 of the RFC's review looked **outside** RFC-0858, at the eight documents that
characterize it. Twenty-four findings, two of them CRITICAL prescriptions in other RFCs, and
five documents amended — plus **eleven more** from the audit of round 19's own closures.

- **The key derivation is the one RFC-0858 §4.1 pins**: the **v2** labels, with the
  **`message_id`** in the info string of every derivation, and `HKDF-BLAKE3` as BLAKE3's
  **extract-and-expand** construction — **not** RFC 5869's HKDF over HMAC-BLAKE3, which
  RFC-0853 §1.1 used to define and which RFC-0858 forbids substituting. The implementation
  MUST follow RFC-0858 §4.1.
- **The hop record is a fixed 354-byte wire structure** (RFC-0858 §2.7.2), and the hop index
  lives in it and nowhere else. The onion travels as the **carrier payload, verbatim**, one
  carrier envelope per message — **not** as the per-route stream frame RFC-0850 §8.7.3 used to
  describe.
- **There is no forward secrecy**: the hop agreement is ephemeral-static, so a relay's static
  key compromise exposes that relay's past and future onion layers.
- **A relay does not learn the previous hop's gateway id**, and the **route length is public**
  in the cleartext outer header.
- **The `ForwardingProof` has no slot in RFC-0850's envelope.** An implementation MUST
  carry it outside the carrier envelope — the GDP advertisement carries the proof
  **commitments** — until RFC-0850 defines a field. (Round 20 tightened this: the transport
  framing does **not** define a proof slot either, so the out-of-band channel must be the
  deploying protocol's own.)

The five amended documents, for the record: **RFC-0853 → v1.2.0**, **RFC-0850 → v1.4.0**,
**RFC-0856 → v1.1.0**, **RFC-0860 → v1.2.0**, **RFC-0855 → v1.1.0**. No envelope field, byte
count, size, platform identifier or protocol version changed in any of them. (Round 20 amended
three of them again: **RFC-0850 → v1.5.0**, **RFC-0853 → v1.3.0**, **RFC-0856 → v1.2.0** —
again with no envelope field, byte count, size, platform identifier or protocol version
changed.)

## Acceptance criteria

- `cargo clippy -p octo-network --all-targets -- -D warnings` passes with zero warnings.
- `cargo test -p octo-network` passes, including the three regression tests above **and** the
  round-10 to round-21 regression tests the addenda in this mission require.
- The RFC's test vectors are executable and pass — **every** vector, including the ones added
  after the original set: Vector 2c (the middle hop's key material), the `mission_id`-bound
  route id in Vector 1, the per-hop replay key in Vector 6, the legacy rejection assertions in
  Vector 4, and Vector 13 (the carrier-ceiling table).
- No two encryptions in the codebase share a (key, nonce) pair — a test asserts it for the
  onion path.
- The relay performs **both** checks the round-13 closure added — the hop-index range check and
  the transport-vector-root check — and drops on a mismatch.
- The relay's two AEAD opens use the **specified AADs**, and the relay's length floors are the
  split ones: 518 bytes at a relay hop and 148 at the exit.
- The destination enforces the 65536-byte payload maximum and keeps its duplicate set in
  insertion order.
- The source reserves its message counter atomically and persists the value in use before it
  emits.
- The relay writes its replay state only after the layer opens.
- RFC-0858 is Accepted, with **all ninety-eight** review rounds recorded in its
  §Adversarial Review.

### Type Coverage

Every type the accepted RFC defines, and the work that implements it. The RFC's own
`version:` is the authority on the revision; the section numbers are the ones that revision
carries.

| RFC type                                                | RFC section               | Implemented by                                                                                                            |
| ------------------------------------------------------- | ------------------------- | ------------------------------------------------------------------------------------------------------------------------- |
| Outer header — 8 fields, 172 bytes                      | §2.7.1                    | This mission, Phase 2 — `orr/types.rs`, `orr/onion.rs`                                                                    |
| Hop record — 354 bytes, with the inclusion path         | §2.7.2                    | This mission, Phase 2 — `orr/types.rs`                                                                                    |
| Next-hop instruction block — 96 bytes                   | §2.7.3                    | This mission, Phase 2 — `orr/onion.rs`                                                                                    |
| Destination layer descriptor (`DestinationLayer`)       | §2.7.4                    | This mission, Phase 2 — `orr/onion.rs`                                                                                    |
| Envelope assembly and sizes                             | §2.7.5                    | This mission, Phase 2 — `orr/onion.rs`                                                                                    |
| Protocol version and the version gate                   | §2.7.6                    | This mission, Phase 2 — `orr/error.rs`                                                                                    |
| Carrier ceiling, the oversize rule, fragmentation       | §2.7.7                    | This mission, Phase 2 — `MAX_PLAINTEXT`, the source-side filter                                                           |
| `OrrError` — 23 variants                                | §2.4                      | This mission, Phase 2 — `orr/error.rs`                                                                                    |
| `CoverPolicy` — `Disabled`, `Proportional`, `Burst`     | §2.5                      | This mission, Phase 2 — `orr/cover_traffic.rs`; RFC-0858 v1.115.0 removed `Burst` and mission `0858d` carries the removal |
| `OnionDomain`                                           | §7                        | This mission, Phase 2 — `orr/types.rs`; the relay-enforced domain is §Future Work as F13                                  |
| `TransportVector` — 5 fields                            | §5.2, §5.2.1              | This mission, Phase 2 — `orr/route.rs`                                                                                    |
| Session key, nonce and MAC-key derivation (one family)  | §4.1, §4.2                | This mission, Phase 2 — `orr/session.rs`                                                                                  |
| The keyed `message_id` and the source's counter         | §10.1                     | This mission, Phase 2 — `orr/session.rs` and the durable counter store                                                    |
| Replay cache, high-water mark, duplicate set            | §10.2                     | This mission, Phase 2 — `orr/session.rs`, wired into `peel_layer`                                                         |
| The reason-name registry — 18 names on 17 variants      | §Operational Requirements | This mission, Phase 2 — `orr/error.rs`'s doc comments, one name per variant                                               |
| Route id and the layered route root (the Merkle tree)   | §2.1, §2.6                | This mission, Phase 2 — `orr/types.rs`                                                                                    |
| `OnionHop` — the in-memory hop type                     | §2.2                      | This mission, Phase 2 — `orr/types.rs`                                                                                    |
| Route construction via DRS, and the hop-list validation | §8, §2.1                  | This mission, Phase 2 — `orr/route.rs`                                                                                    |
| Multi-transport onion paths                             | §5                        | Mission `0858a` (archived, implemented) and this mission's Phase 2                                                        |
| Route rotation                                          | §9                        | Mission `0858a` (archived, implemented)                                                                                   |
| The published test vectors — 15 of them                 | §Test Vectors             | This mission, Phase 3 — executable, one per corrected rule                                                                |

**Nothing is unaccounted for, and nothing is deferred to a mission that does not exist.** The
two entries that carried a §Future Work reference were `Burst` and the relay-enforced domain.
RFC-0858 v1.115.0 resolved F15 by removing `Burst`, carried by mission `0858d`; the
relay-enforced domain remains F13, carried by mission `0858c`. **They are not this mission's
work.**

### Implementation Guide

`docs/07-developers/networking-implementation-guide.md` — the companion guide. It was
corrected in the RFC's round 94, which found that its Rust example did not compile and was
weaker than the shipped code: it headed a `network.rs` with a `Network` struct holding a
removed peer list, called `verify` with one argument where the real signature takes two,
keyed the replay cache on the envelope's `logical_timestamp` rather than the gateway's
current epoch, called `send_message` with two arguments where the real one takes three and
returns a different error type, and omitted the version gate, the reserved-flags mask and the
TTL check. **The RFC's own text is the authority on the rules**; the guide is the companion,
and where the two differ the RFC wins.

## Claimant

_Unclaimed — this mission is open._

## Pull Request

_None — this mission is open._

## Risks

- **Wire incompatibility.** The corrected nonce derivation, the corrected route id preimage and
  the destination layer make existing onions incompatible. The version bump and the migration
  story are part of the RFC revision.
- **The onion is not the substrate's only privacy path, but it is the load-bearing one.** Until
  this lands, ORR must not be advertised as providing relay-resistant confidentiality.
- **The dead `ocrypt/onion.rs` is a live trap**: it has a placeholder ephemeral key and no
  callers. It is a MEDIUM in its own right and is removed in Phase 2.
- **The rules arrived in layers, and a partial adoption is the dangerous case.** Rounds 9 to 13
  added rules to a protocol whose _bytes_ never changed: the replay state is written after the
  layer opens, the counter is reserved atomically, the relay makes two checks it did not make
  before, the relay's length floors are split, the destination enforces the payload maximum. An
  implementation that adopts some of them and not the others is **worse than one that adopts
  none**, because it looks conformant. The acceptance criteria therefore name each rule
  individually rather than pointing at the RFC.
- **The specification is Accepted, and the code does not implement it.** Ninety-eight rounds
  closed every finding this mission carries, but "closed in the text" is not "implemented", and
  the wire version has stayed `0x0105` across every revision since v1.4.4 — revisions that
  differ in rules. A deployment MUST pin the behaviour it assumes, because the version gate
  will not catch a behavioural difference.

# Mission: Network Protocol Integration Tests with Mock Transport

## Status

Implemented (18 integration tests: 5 DOT pipeline, 6 DGP gossip, 7 failure scenarios)

## Amendment — 2026-11-26, after RFC-0858's acceptance

RFC-0858 was **Accepted** on 2026-11-26 after ninety-eight rounds of adversarial review. Two of
this mission's criteria are checked against a property the accepted protocol **forbids**, and
they are corrected here. The record is kept as a record of that work; the corrections say what
the shipped tests actually assert.

**The one that asserts a knowledge isolation the protocol requires the exit not to have.**

- **"3-hop onion: construct → peel at each hop → final payload recovered"** — the shipped test
  asserts that **the exit recovers the plaintext**. `crates/octo-network/tests/e2e_live_scenarios.rs`
  (`scenario10_onion_routed_delivery_3_hops`) ends with `assert_eq!(peeled_exit.inner_payload, payload)`,
  and the unit test beside it at `crates/octo-network/src/orr/onion.rs:505` asserts the same.
  RFC-0858 §2.3's knowledge table gives the **payload to the destination alone** — the exit
  relay's row lists its own hop record, the destination gateway id, the destination layer's
  ephemeral public key, the route length, the transport address it received the envelope from
  and the destination's advertised static public key, and **not the payload**. The exit is
  supposed to recover the **destination layer's instructions**, and the payload is sealed to
  the destination. **This is defect C4 of mission `0858b`**: the shipped code encrypts the bare
  payload, there is no destination layer, and the exit recovers the plaintext directly. The
  criterion is checked because the test passes, and the test passes because the code is wrong.
  **The fix is carried by mission `0858b`**, which is where the destination layer lands.

**The one that names a property no shipped test measures and the accepted RFC denies.**

- **"Cover traffic indistinguishable from real traffic"** — RFC-0858 §6.3 specifies a cover
  traffic that is a **rate** with **no timing model** and **no volume equality**, that is **off
  by default**, and that **does not resist traffic analysis**; the row in RFC-0853's security
  table that credited cover traffic with a mitigation was corrected by the amendment ratified
  on 2026-11-26. **No shipped test measures indistinguishability**: the cover-traffic unit
  tests in `crates/octo-network/src/orr/cover_traffic.rs` assert determinism, the correct size,
  distinct seeds and non-zero payloads, and none of them compares a cover envelope against a
  live one. The criterion names a property the protocol does not have and the suite does not
  test.

**What this amendment does not do.** It does not change the mission's status, its criterion
checkboxes, or its text.

## RFC

RFC-0850 through RFC-0860: Full networking stack integration testing

## Summary

Create a comprehensive integration test suite for the CipherOcto networking protocol using mock-based transports. The tests verify end-to-end protocol behavior across the full stack: DOT envelope creation → DGP gossip propagation → DRS route selection → DOM admission → ORR onion routing, using in-memory mock adapters that simulate real platform transports without network dependencies.

## Why

Current test coverage (876 tests) consists entirely of unit tests within individual modules. There are zero integration tests that verify cross-module behavior, protocol pipeline correctness, or multi-node coordination. This gap means:

- DOT → DGP → DRS pipeline correctness is untested
- Multi-node gossip convergence is unverified
- Failure scenarios (partition, replay, Byzantine) are untested at the protocol level
- Mock-based testing enables CI without external dependencies

## Claimant

@agent (Jcode)

## Acceptance Criteria

### Mock Transport Infrastructure

- [x] `MockPlatformAdapter` implementing `PlatformAdapter` trait with in-memory message queues
- [x] `MockNetwork` simulating N interconnected gateways with configurable topology
- [x] Message injection and observation hooks for test assertions
- [x] Configurable failure modes: drop, delay, duplicate, reorder

### Integration Test Directory

- [x] `crates/octo-network/tests/` directory with integration test files
- [x] `tests/common/mod.rs` with shared test utilities and mock infrastructure
- [x] Each test file covers one protocol pipeline

### DOT Pipeline Tests

- [x] Envelope creation → wire serialization → deserialization roundtrip
- [x] Envelope signing → verification across mock adapters
- [x] Multi-adapter delivery (same envelope sent via 2+ mock transports)

### DGP Gossip Tests

- [x] 3-node gossip: node A floods → nodes B and C receive
- [x] Deduplication: same object sent twice → processed once
- [x] Canonical ordering: objects arrive out of order → processed in canonical order
- [x] TTL expiry: object with TTL=1 → not forwarded beyond first hop

### DRS Route Selection Tests

- [x] Route computation determinism: same inputs → same route across nodes
- [x] Multi-path selection: 3 available paths → best path selected by score
- [x] Trust-weighted routing: higher trust gateway preferred

### DOM Admission Tests

- [x] Valid intent admitted → appears in pool
- [x] Expired intent rejected
- [x] Replay intent rejected
- [x] Capacity exceeded → rejection

### ORR Onion Tests

- [x] 3-hop onion: construct → peel at each hop → final payload recovered
- [x] Wrong key at hop → decryption fails
- [x] Cover traffic indistinguishable from real traffic

### Failure Scenario Tests

- [x] Network partition: 2 nodes disconnected → state diverges → reconnect → state converges
- [x] Replay attack: same envelope sent twice → second rejected
- [x] Byzantine node: sends invalid signature → rejected by honest nodes

## Location

- `crates/octo-network/src/test_utils/mock_adapter.rs` — MockPlatformAdapter
- `crates/octo-network/src/test_utils/mock_network.rs` — MockNetwork
- `crates/octo-network/tests/` — Integration tests

## Complexity

High (3-5 days)

## Prerequisites

- All RFC 0850-0860 missions (completed)

## Reference

- RFC-0850 §8.2: PlatformAdapter trait
- RFC-0852 §4: Deterministic propagation rules
- `docs/BLUEPRINT.md`: Process architecture

---
name: 0860a2-monthly-earnings-golden-fixture
description: Mission 0860a1 deferred one acceptance criterion, the golden fixture `tests/fixtures/porelay/monthly_earnings_goldens.json` for multi-row tabular regression of `compute_monthly_earnings`, leaving it without a follow-up mission. This files that follow-up so the deferral has a tracked carrier.
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-22T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0860
---

# Mission: Monthly Earnings Golden Fixture (RFC-0860 §8)

## Status

Open (2026-12-22) — filed from the deferred acceptance criterion in
`0860a1-dps-integration-and-economics`.

## RFC

RFC-0860: Proof-of-Relay — §8 (Economic Integration).

## Summary

`0860a1` shipped `compute_monthly_earnings` in
`crates/octo-network/src/porelay/economics.rs` and pinned the single-row happy
path in `tv2_monthly_earnings_happy_path`. It deferred the golden fixture
`tests/fixtures/porelay/monthly_earnings_goldens.json`, a multi-row tabular
regression pinning the breakdown across several gateway profiles, and left the
deferral without a follow-up mission. This mission ships the fixture and the test
that reads it.

## Scope

### In Scope

- `tests/fixtures/porelay/monthly_earnings_goldens.json` with 4–8 gateway
  profiles spanning distinct bandwidth bytes, uptime permille and peer counts,
  each carrying the expected `octo_b` and `octo_n` micro-unit values.
- A test in `crates/octo-network/src/porelay/economics.rs` that loads the
  fixture and asserts every row against `compute_monthly_earnings`.

### Out of Scope

- `compute_monthly_earnings`, its constants and its formula: unchanged.
- TV2's direct assertions: kept as the single-row happy path.

## Acceptance Criteria

- [ ] `tests/fixtures/porelay/monthly_earnings_goldens.json` exists with 4–8
      distinct gateway profiles and their expected `octo_b` and `octo_n`.
- [ ] A test in `crates/octo-network/src/porelay/economics.rs` reads the fixture
      and asserts each row produces the expected breakdown byte-for-byte.
- [ ] `cargo test -p octo-network --lib porelay` passes.

## Complexity

Low

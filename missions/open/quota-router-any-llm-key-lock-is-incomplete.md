# Mission: The ANY_LLM_KEY Lock Does Not Cover Every Test That Touches The Variable

> `resolve_api_key` falls back to the process-global `ANY_LLM_KEY`. Three of the four tests that set it hold a mutex; the fourth does not, and the test that asserts its absence does not either. `Coverage` fails intermittently on a race that has nothing to do with the code under test.

## Status

Open

## RFC

None. This is test infrastructure in `quota-router-core`, not a protocol
defect. RFC-0850 §8.5's fragmentation work is unrelated and is **not** the
cause — see §Evidence it is pre-existing.

## Dependencies

None blocking.

## Summary

### The fallback the tests are racing on

```rust
// crates/quota-router-core/src/proxy.rs:642-659
fn resolve_api_key(provider: &Provider, config_key: Option<&str>) -> Option<String> {
    // Priority 1: Config key (from GatewayConfig deployment)
    ...
    // Priority 2: ANY_LLM_KEY universal env var
    if let Ok(key) = std::env::var("ANY_LLM_KEY") {
        if !key.is_empty() {
            return Some(key);
        }
    }
    // Priority 3: Provider-specific env var
    provider.get_api_key()
}
```

`ANY_LLM_KEY` is read from the process environment, and cargo runs unit tests
as **parallel threads in one process**, so `std::env::set_var` is global state
shared by every test in the binary.

### The lock exists and is incomplete

The authors knew. `proxy.rs:3414-3419` says:

> Serializes the `test_resolve_api_key_any_llm_*` tests so they don't race on
> the global `ANY_LLM_KEY` env var (cargo test runs unit tests in parallel;
> `set_var` is process-global). Without this lock, a later test can read
> `universal-key` left over from an earlier one.

Three tests take `ANY_LLM_KEY_LOCK` (`:10601`, `:10617`, `:10632`). **Four**
tests set the variable (`:10603`, `:10619`, `:10634`, `:12150`). The setter at
`:12150` does not hold the lock:

```rust
// crates/quota-router-core/src/proxy.rs:12147-12157 — no guard
fn test_resolve_api_key_uses_any_llm_key_fallback() {
    std::env::remove_var("ANYLLMPROV4_API_KEY");
    std::env::set_var("ANY_LLM_KEY", "universal-key");
    let provider = Provider::new("anyllmprov4", "https://example.com");
    let resolved = resolve_api_key(&provider, None);
    assert_eq!(resolved, Some("universal-key".to_string()));
    std::env::remove_var("ANY_LLM_KEY");
}
```

### The reader that fails

`test_resolve_api_key_none_when_missing` (`proxy.rs:3467`) also holds no lock,
and it asserts the **absence** of a key:

```rust
fn test_resolve_api_key_none_when_missing() {
    std::env::remove_var("TESTPROV3_API_KEY");
    let provider = Provider::new("testprov3", "https://example.com");
    assert_eq!(resolve_api_key(&provider, None), None);
}
```

If the unguarded setter is between its `set_var` and its `remove_var` on
another thread, this reads `Some("universal-key")` and fails with
`left: Some("universal-key")`, `right: None` — exactly the observed failure.

A lock held only by *some* of the writers protects nothing: the unguarded
writer can still be mid-flight while the unguarded reader runs. A reader that
asserts absence needs the lock as much as a writer does.

### Why it is intermittent

The window is the few instructions between `set_var` and `remove_var` in one
test, overlapped by another test's `resolve_api_key` call. Whether the
scheduler produces that overlap varies run to run, which is why `Coverage` has
passed on many commits and failed on one.

## Evidence it is pre-existing

`Coverage` succeeded on every commit from `b1ae18b81` through `ed5611866` —
including commits from the adapter and RFC work — and failed once, on
`a643acb9a`. That commit changed only `crates/octo-adapter-bluetooth/src/lib.rs`.
`quota-router-core` is untouched by it, and no dependency of
`quota-router-core` changed. The failing test and all four setters predate the
adapter work.

The `CI` and `Rust CI` workflows both **succeeded** on `a643acb9a`, so the
adapter and `octo-network` changes in that commit are verified.

## Acceptance Criteria

- [ ] Every test that sets `ANY_LLM_KEY` holds `ANY_LLM_KEY_LOCK` for the
      whole span from before its first `set_var` to after its last
      `remove_var`.
- [ ] Every test that calls `resolve_api_key` and asserts on the **absence** of
      a key holds the same lock, because absence is a property of the global
      variable.
- [ ] The lock is not split into "writer lock" and "reader lock". A reader
      that does not exclude writers is not protected.
- [ ] A regression test demonstrates the race is closed. A test that cannot
      fail is not a gate.
- [ ] `Coverage` runs green across repeated invocations, not once.

## Must Not Happen

- **Do not make `resolve_api_key` itself take a lock.** The race is a property
  of the tests' use of process-global state, not of the function. A lock in
  production code to satisfy a test would be a defect.
- **Do not "fix" this by deleting the assertion or by ignoring the test.** The
  test is asserting a true property — `resolve_api_key` does return `None`
  when nothing is set — and it is the isolation that is broken.
- **Do not attribute this to the adapter or RFC-0850 work.** The evidence in
  §Evidence it is pre-existing rules that out.
- **Do not rely on `--test-threads=1`.** It would mask the defect in the
  default configuration that CI actually runs.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Why this was noticed

It surfaced as a `Coverage` failure while the constrained-carrier substrate
work was in flight, and the first question was whether that work caused it. It
did not: the failing commit touches one adapter file, `CI` and `Rust CI` both
passed on it, and the racing tests are older than the work. Recording that
here so the next reader does not re-litigate it.

### Verified

`resolve_api_key` was read at `crates/quota-router-core/src/proxy.rs:642-662`.
The lock's declaration and its own comment were read at `:3414-3419`. Lock
acquisitions were enumerated by grepping `ANY_LLM_KEY_LOCK.lock()` (three
sites) and `set_var("ANY_LLM_KEY"` (four sites), which is how the unguarded
setter at `:12150` and the unguarded absence-asserting reader at `:3467` were
found. `Coverage` conclusions were read from the GitHub Actions run list
across `b1ae18b81` through `ed5611866`.

### What has landed (2026-12-09)

The lock now covers every test in the module that writes `ANY_LLM_KEY` or
calls `resolve_api_key`, held from before the first `set_var` to after the
last `remove_var`. The unguarded setter and the unguarded absence-asserting
reader named above both take the lock, as do the two readers added since.

A regression gate, `any_llm_key_guard_scan_below_is_exhaustive`, scans the
test module's own source and fails when a site touches the variable without
holding the lock. It is a source scan rather than a timing test because the
defect is a scheduling race: a behavioural test only observes it when the
scheduler happens to interleave, and a gate that cannot fail is not a gate.
It was checked in the failing direction by removing one guard and confirming
it fails naming the unguarded site.

`resolve_api_key` itself does not take the lock, per §Must Not Happen. The
mission's status is unchanged; this records the work rather than closing it.

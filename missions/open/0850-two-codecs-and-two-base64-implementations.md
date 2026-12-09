# Mission: 0850 Two Fragment Codecs and Two Base64 Implementations

> **Resolved in `c22127bac`.** `encode_fragment_ref` and `decode_fragment_ref`
> are deleted, not deprecated — they had no non-test caller across
> twenty-five adapters. `b64url_encode` and `b64url_decode` now delegate to
> `base64::engine::general_purpose::URL_SAFE_NO_PAD`, so `DOT/1/` and `DOT/F/`
> accept exactly the same inputs; the hand-rolled decoder had accepted a
> single trailing base64 character, which encodes no byte string.
> `detect_mode`'s stale `RAW/` comment is corrected.

> `octo-network` carries a second `DOT/F/` codec and a hand-rolled base64 alongside the `base64` crate's. The duplicate codec is test-only, and the two base64 implementations disagree on malformed input.

## Status

Open.

## Correction — what has landed since this was filed (2026-12-09)

Verified by reading `crates/octo-network/src/dot/transport.rs` and grepping the
tracked tree at `8bd26ef43`. Both defects are gone; `## Status` above still
reads "Open."

**Claims that no longer hold.**

- "`dot::transport` carries a second pair for the same prefix."
  `encode_fragment_ref` and `decode_fragment_ref` have **no definition** in the
  tracked tree — the only hits are in an untracked worktree copy under
  `.claude/worktrees/`, which git does not carry. The banner's "deleted, not
  deprecated" is accurate.
- "The two base64 implementations disagree on malformed input."
  `b64url_encode` (`crates/octo-network/src/dot/transport.rs:174`) and
  `b64url_decode` (`:179`) both delegate to
  `base64::engine::general_purpose::URL_SAFE_NO_PAD`; the hand-rolled decoder
  that accepted a single trailing base64 character is gone.
- "`detect_mode`'s stale `RAW/` comment" — the comment at `:13` and the
  doc at `:36` now describe `RAW/{binary}` consistently, and `:125` states the
  prefix is not among the recognised modes.

**What remains open.** Nothing in the mission's scope. The lifecycle move is a
human's.

**Not verified.** I did not run the crate's tests, so the banner's claim that
`DOT/1/` and `DOT/F/` now accept exactly the same inputs is verified by reading
the delegation, not by execution.

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — **§9.5 Fragment Wire
Layout and Frame Budget** (URL-safe unpadded base64), **§8.6 Payload Encoding**.

## Dependencies

None blocking. The canonical codec is `dot::fragment_frame`; this mission
removes what duplicates it.

## Summary

### A second `DOT/F/` codec

`dot::fragment_frame` owns the `DOT/F/` wire form: it serialises §9.5's layout
and base64-encodes it. `dot::transport` carries a second pair for the same
prefix:

```rust
// crates/octo-network/src/dot/transport.rs:121-132
pub fn encode_fragment_ref(fragment_b64: &str) -> String {
    format!("DOT/F/{}", fragment_b64)
}

pub fn decode_fragment_ref(text: &str) -> Option<&str> {
    text.trim().strip_prefix("DOT/F/").filter(|data| !data.is_empty())
}
```

These take an **opaque** base64 string and never touch §9.5's layout, so a
caller using them produces a frame that `decode_fragment_frame` cannot parse.
They have **no non-test caller** — every adapter uses `fragment_frame`.

A second codec for the same prefix is the shape of defect that produced IRC's
divergent fragment format in the first place: a reader finds two encoders,
picks one, and the other interoperates with nothing.

### Two base64 implementations that disagree

`dot::transport` also carries a hand-rolled base64url pair, commented "no
external crate dependency":

```rust
// crates/octo-network/src/dot/transport.rs:173-236
const B64_ALPHABET: &[u8] = b"ABC...0123456789-_";
pub fn b64url_encode(data: &[u8]) -> String { ... }
pub fn b64url_decode(s: &str) -> Result<Vec<u8>, String> { ... }
```

`dot::fragment_frame` uses `base64::engine::general_purpose::URL_SAFE_NO_PAD`
for the same alphabet. They are not equivalent on malformed input. The
hand-rolled decoder iterates `bytes.chunks(4)` and pushes one output byte for a
final group of length 1:

```rust
let c0 = val(chunk[0])? as u32;   // chunk.len() == 1
...
out.push((triple >> 16) as u8);   // emits a byte from a single character
```

A single trailing base64 character is not a valid encoding of any byte string,
and `URL_SAFE_NO_PAD` rejects it. So `DOT/1/` and `DOT/F/` — the two halves of
the same canonical encoding, in the same crate — accept different inputs. The
`DOT/1/` side is used by `octo-adapter-quic` and `octo-adapter-p2p`, and by
`octo-adapter-whatsapp`'s media reference.

`octo-network` already depends on `base64 = "0.22"`, so the "no external crate
dependency" comment is no longer true of the crate.

## Acceptance Criteria

- [ ] `encode_fragment_ref` and `decode_fragment_ref` are **deleted**, not
      deprecated. Nothing outside tests calls them, and a second encoder for a
      normative prefix is a trap for the next reader.
- [ ] `b64url_encode`/`b64url_decode` delegate to
      `base64::engine::general_purpose::URL_SAFE_NO_PAD`, so `DOT/1/` and
      `DOT/F/` accept exactly the same inputs. Their public signatures may stay
      if callers depend on them.
- [ ] A test asserts that a base64 body with a single trailing character is
      **refused** on both the `DOT/1/` and `DOT/F/` paths.
- [ ] The "no external crate dependency" comment is removed or corrected.
- [ ] `detect_mode`'s `RAW/` comment is corrected or the function is withdrawn.
      §8.6 no longer defines `RAW/{binary}`, and the comment at `transport.rs:146`
      still describes it as a mode that "has no prefix — detected by binary
      content", which `detect_mode` does not do: it returns `None`.

## Must Not Happen

- **Do not keep the duplicate codec behind a deprecation.** The tree is
  pre-production and owes no compatibility guarantee; a parallel abstraction
  with no caller is dead machinery that reads as coverage.
- **Do not reimplement base64 again.** One engine, from the crate already in
  the dependency graph.
- **Do not "fix" the hand-rolled decoder's leniency in place.** Replacing it
  with the crate's engine is the fix; patching one branch leaves two
  implementations that can drift again.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Verified

Read before filing: `encode_fragment_ref`/`decode_fragment_ref`
(`crates/octo-network/src/dot/transport.rs:121-132`), `detect_mode`
(`:137-149`), `b64url_encode`/`b64url_decode` (`:173-236`), `decode_text_ref`
and `encode_text_ref` (`:151-169`); the `base64` dependency in
`crates/octo-network/Cargo.toml`; and the callers of the `transport` helpers
across all adapters — `octo-adapter-quic` (`lib.rs:916`),
`octo-adapter-p2p` (`lib.rs:81,85`), `octo-adapter-whatsapp`
(`adapter.rs:26-27`, `media_ref.rs:19`). No adapter calls the fragment-ref
pair.

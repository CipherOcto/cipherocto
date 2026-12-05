---
name: dev-mode-placeholder-keys-are-reachable-in-release-builds
description: "octo-cli's capability mint signs with a hardcoded [0u8; 32] root secret and identity rotate with a hardcoded [1u8; 32] seed, both behind a dev gate that admits --dev and --mode dev at runtime. The guard's own comment says production builds cannot reach the placeholder signing path, and the integration test that pins the gate says release builds must refuse — but a release build does reach it whenever the operator passes --dev, because the flag is a global clap argument compiled into every build. The exposure is bounded: verification takes the root secret as a parameter and recomputes the chain, so a zero-root token verifies only against a verifier that itself supplies the zero secret, and no production caller does. What is undecided is whether a known-key path should ship in a release binary at all."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0011
    - RFC-0957
---

# Mission `dev-mode-placeholder-keys-are-reachable-in-release-builds` v1.0

## Status

**Wording corrected; release posture still open.** Every comment and test
message that claimed a guarantee the code does not provide now states what the
gate actually does.

What remains open is the deployment decision (scope items 2 and 3). A
structural refusal of the zero root secret at verification was measured and
rejected for now: the dev path exists so a developer can mint locally, and
`verify_signature` takes the root secret as a parameter, so refusing the
placeholder there would break the dev workflow it was built for rather than
close a production hole. The measured exposure is unchanged — a zero-root token
verifies only against a verifier that itself supplies the zero secret, and no
production call site does.

## The finding

`octo capability mint` signs a capability with a **hardcoded zero root
secret**:

```rust
octo_cap_macaroon::mint(&[0u8; 32], unlocked.active_identity(), holder_did, &caveats)
```

The guard above it is a runtime check, not a build-configuration one:

```rust
#[cfg(not(test))]
{
    if !super::identity::is_dev_mode(cli) {
        return Err(OctoCliError::Internal(
            "root secret derivation not wired; defer until substrate amendment lands"
                .to_string(),
        ));
    }
    // Dev-mode non-test path falls through to the substrate mint below.
}
```

and `is_dev_mode` is `cli.mode.mode == OperatorMode::Dev || cli.mode.dev`,
where `dev` is a **global clap flag** (`#[arg(long, global = true)]`) compiled
into every build. So a release binary reaches the placeholder mint whenever
the operator passes `--dev` or `--mode dev`.

The comment on that guard states the opposite:

> R20 Lens-4 F2: the guard admits ONLY dev mode (`--mode dev` / `--dev`) or
> test builds. **Production builds cannot reach the placeholder signing path.**

The first sentence is accurate; the second is not. The accurate statement is
that a release build refuses unless the operator passes the dev flag. The
integration test that pins the gate repeats the stronger claim —
`crates/octo-cli/tests/identity_cfg_guard.rs` says "release builds must refuse
both via `is_dev_mode(cli)`" — but what it actually asserts is structural: that
a `#[cfg(not(test))]` block precedes the hardcoded call. It does not assert
that a release build refuses, and it cannot, because one does not.

`octo identity rotate` has the same shape with a different constant: a
hardcoded successor seed `IdentityKey::from_seed([1u8; 32])`, which the source
itself describes as "a publicly-known, signature-forgeable test seed". A third
dev path, `active_signer_for_did`, returns a `DevSigner { pk: [0xA1u8; 32] }`
— a fixed public key — for role binding.

## Why it matters

The tree is explicit that these constants are dangerous: the mint comment says
the placeholder "would let an attacker forge a known `cap_id`", and the rotate
comment says the seed "would be a publicly-known, signature-forgeable test
seed if it ever ran in production". The gate exists to keep them away from
production. The gate's documentation says it does that categorically; the code
does it conditionally, on a flag any operator can pass.

This is a documentation defect with a security edge: a reviewer reading the
comment concludes the placeholder is unreachable in a shipped binary and stops
looking. Whether it is also a security defect depends on the answer to §Measured
2 below, which is why this is filed rather than fixed.

## Measured since filing

### 1. The dev flag is a runtime flag in every build

`OperatorModeFlags::dev` is declared `#[arg(long, global = true)]`. There is no
`cfg` on it. `--mode dev` is likewise a value of a runtime enum. So the
"dev/test builds" phrasing in the guard comment describes an intent, not a
build property.

### 2. The exposure is bounded by how verification works

`Macaroon::mint` derives `chain[0]` from the root secret
(`split_felts(root_secret)`) and embeds `root_secret_hash = blake3(root_secret)`
so a verifier can confirm the secret it holds matches. `Macaroon::verify_full`
takes `root_secret: &[u8; 32]` as a parameter and recomputes the chain through
`verify_signature`.

So a token minted under `[0u8; 32]` verifies **only** against a verifier that
itself supplies the zero secret. A production verifier holding a real root
secret rejects it — fail-closed. A sweep for `[0u8; 32]` across `crates/` found
no production call site that passes the zero secret to any verification path;
the only non-test uses are the mint call above and the `DevSigner` constant.

The residual risk is therefore not "anyone can mint a capability production
accepts". It is:

- a dev-minted token carries a `cap_id` and a `root_secret_hash` derived from
  a public constant, so it is forgeable by anyone who wants to construct
  another token under the same zero root; and
- any verifier that is handed the zero secret — a test harness, a dev-mode
  verifier, or a future code path that defaults the secret — accepts the whole
  family.

### 3. The gate is consistent, so the fix is a policy question

Every dev path reads the same single helper (`is_dev_mode`), and the helper's
doc explains the OR semantics and why a future refactor must not widen them.
The tree is not drifting; it is making one consistent choice. The question is
whether that choice is right for a release binary.

## What was done

Four places overclaimed the guarantee; all four now state the real one —
"refused unless the operator explicitly passes the dev flag":

- `commands/capability.rs` — the guard comment ("Production builds cannot
  reach the placeholder signing path") and the `cfg(test)` branch comment
  ("unreachable from release builds").
- `tests/identity_cfg_guard.rs` — the module doc ("release builds must refuse
  both") and the assertion message ("release builds must refuse hardcoded
  seed/root paths"). The assertion itself is unchanged and still correct: it
  pins that a `#[cfg(not(test))]` block precedes the hardcoded call, which is
  what keeps the path from being reachable with no flag at all.
- `tests/e2e_l3_multinode.rs` — "production builds cannot reach this path",
  in a comment that two lines later describes a release binary reaching it via
  `--mode dev`.

Scope item 4 is satisfied for the wording: the test no longer describes a
guarantee it does not assert.

1. Correct the guard comment and the `identity_cfg_guard.rs` doc comment to
   state what the gate actually does: a release build refuses unless the
   operator passes `--dev` or `--mode dev`.
2. Decide whether the known-key paths should exist in release builds at all.
   The alternatives are a `cfg(feature = "dev")` gate that removes them from
   release binaries, or keeping the runtime flag and accepting the documented
   exposure. This is a deployment decision, not a code question.
3. If the runtime flag stays, decide whether a token whose `root_secret_hash`
   equals `blake3([0u8; 32])` should be refused structurally at verification,
   so a dev-minted token cannot be mistaken for a real one by any verifier.
4. Extend `identity_cfg_guard.rs` so it pins the behaviour it claims to pin —
   either the refusal, or the fact that the flag admits it.

## Acceptance criteria

- No comment or test claims a guarantee the code does not provide.
- The release-build posture of the known-key paths is a recorded decision, not
  an accident of wording.
- If the runtime flag is kept, a dev-minted token is distinguishable from a
  real one at verification, or the decision to leave it indistinguishable is
  recorded with its reason.

## Why this is filed rather than attempted

Item 1 is a two-line correction and could land immediately. Items 2 and 3 are
the substance: whether a shipped binary may contain a publicly-known signing
key behind a flag, and whether a zero-root token should be structurally
refusable. Neither is derivable from the tree — the tree contains the flag, the
constants and a comment asserting a stronger guarantee than either provides.
Fixing the wording alone would leave the posture undecided while removing the
evidence that it was undecided.

# Wallet Implementation Guide

How the `octo-wallet` crate is laid out and how its pieces fit together: the
Ed25519 identity substrate, the encrypted provider-key vault, the Starkli-shaped
keystore, capability key derivation, the identity store, and the CLI binary.

**The RFCs:** `rfcs/accepted/numeric/0102-wallet-cryptography.md` (wallet
cryptography) and `rfcs/accepted/process/0009-identity-management.md` (Ed25519
identity substrate).

**The mission:** `missions/claimed/0102-a-wallet-foundation.md`.

---

## Crate layout

`crates/octo-wallet/` is a workspace member. Its `lib.rs` re-exports the public
surface; the modules underneath are grouped as:

| Area             | Module                                                 | What it owns                                                                       |
| ---------------- | ------------------------------------------------------ | ---------------------------------------------------------------------------------- |
| Identity         | `identity.rs`                                          | `IdentityKey`, `CapabilityKey`, `AudienceId`, `ChannelId`, `derive_capability_key` |
| Identity records | `identity_record.rs`                                   | `Did`, `IdentityRecord`, `IdentityRotationEvent`                                   |
| Identity store   | `identity_store.rs`                                    | `WalletStore`, `WalletIndex`, `MIN_PASSPHRASE_CHARS`                               |
| Vault            | `vault.rs`                                             | `Vault`, `VaultFile`, `DecryptedHandle`, passphrase validation                     |
| Keystore         | `keystore.rs`                                          | `StarkliCompat` import/export (chacha20-poly1305 + Argon2id)                       |
| Derivation       | `key_hierarchy.rs`, `role_nonce.rs`                    | per-axis subkeys, mission keys, nonce counters                                     |
| Lifecycle        | `lifecycle.rs`                                         | `LifecycleState` transitions                                                       |
| Key material     | `hsm.rs`, `mpc.rs`, `vault_rotation.rs`, `fs_perms.rs` | signer adapters, key material handling                                             |
| Agents           | `agent.rs`, `agent_id.rs`, `agent_persist.rs`          | agent manifests + registry                                                         |
| Capability       | `capability/`                                          | capability token, verification, dispatch                                           |
| CLI              | `bin/octo-wallet.rs`, `cli_fns.rs`                     | the `octo-wallet` binary and its free-function wrappers                            |

`octo-core` re-exports `octo_wallet::IdentityKey` as the canonical identity type;
its own placeholder `Identity` struct has been deleted.

## Vault

`Vault` stores one provider key per slot at
`<slots_dir>/<slot_id>.vault`. Slot ids are validated against
`[a-zA-Z0-9._-]{1,128}` before any path is built.

- **`Vault::put(slot_id, plaintext, passphrase)`** — derives an AES-256 key with
  Argon2id (m=64MiB, t=3, p=4), encrypts with AES-256-GCM, and writes atomically
  (0o600 temp file + rename + parent-dir sync). The passphrase must be at least
  `MIN_PASSPHRASE_CHARS` (12) characters and must not be one of the static common
  strings; otherwise the call returns `WalletError::WeakPassphrase`. Writers take
  an exclusive advisory `flock` on `<slot_id>.vault.lock`.
- **`Vault::get(slot_id, passphrase, out)`** — takes a shared `flock`, decrypts
  into the caller-owned `out` buffer, and returns a one-shot `DecryptedHandle`
  borrowing it. The caller zeroizes `out` after use.
- **`Vault::list()`** — lists slot ids (the `.vault` files only; lock files are
  excluded).

`Vault::open` creates the slots directory at 0o700; `Vault::open_lazy` defers
directory creation to the first write (used by `WalletStore::open`).

## Starkli-compatible keystore

`StarkliCompat` reads and writes the Starkli v0.3+ JSON envelope with
Argon2id + chacha20-poly1305. This deliberately diverges from the vault's
AES-256-GCM so files interoperate with the Starkli ecosystem; the divergence is
recorded in RFC-0102 §Starkli Keystore Divergence.

```rust
let compat = StarkliCompat;
compat.export(&key, &keystore_path, passphrase)?; // writes Starkli-shaped JSON
let recovered: IdentityKey = compat.import(&keystore_path, passphrase)?;
```

The decoded payload is the 32-byte Ed25519 seed, and the `public_key` field is the
Ed25519 verifying key — not a Stark-curve scalar or point.

## Capability key derivation

`derive_capability_key(identity, audience, channel)` is
`HKDF-BLAKE3(salt = identity seed, info = "cipherocto/cap/v1/{channel_id}",
ikm = audience_did)`. `AudienceId::from_str` validates the canonical
`did:octo:z<base58btc>` form; `ChannelId::from_str` rejects the empty string.

## CLI binary

`octo-wallet` prompts for secrets through `rpassword` or stdin — never argv.

| Subcommand                                                          | Purpose                                     |
| ------------------------------------------------------------------- | ------------------------------------------- |
| `init --node-type <wholesale\|self-host\|hybrid> --seed-out <path>` | generate a seed and write it at 0o600       |
| `import --from starkli --path <keystore.json> [--seed-out <path>]`  | decrypt a Starkli keystore into a seed file |
| `export --to starkli --out <keystore.json> [--seed <path>]`         | write a seed file as a Starkli keystore     |
| `derive-cap --audience <DID> --channel <id> --seed <path>`          | derive a capability key                     |
| `vault put --slot <id> [--stdin]`                                   | encrypt a key into the vault                |
| `vault get --slot <id>`                                             | decrypt and print a vault key               |
| `vault list`                                                        | list slot ids                               |
| `ask publish ...`                                                   | publish a signed marketplace Ask            |

`import` and `export` accept `--passphrase-stdin` for non-interactive use; the
passphrase is read from a single stdin line rather than from a flag.

## Identity store

`identity_store.rs` owns the wiring layer that writes `IdentityRecord` values
(RFC-0011-x): `WalletStore::open`, `register`, `unlock`, `begin_rotation`,
`rotate complete`/`abort`, and the `WalletIndex` on disk. Passphrase acceptance is
enforced at `WalletStore::register` and `unlock` via `MIN_PASSPHRASE_CHARS`.

## Tests

Run the crate's tests with:

```bash
cargo test -p octo-wallet
```

Round-trip and boundary vectors for the keystore live in `keystore.rs` and
`tests/wallet_keystore_cli.rs`; vault tests include the passphrase floor and lock
behaviour; the 10K unlinkability property test lives in `identity.rs`.

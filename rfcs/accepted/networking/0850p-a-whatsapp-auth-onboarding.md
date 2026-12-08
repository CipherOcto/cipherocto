# RFC-0850p-a (Networking): WhatsApp Auth Onboarding CLI

## Status

Accepted (2026-06-16) — v1.17 amendment (2026-12-08) moves the helper's clock read to the canonical `octo_time::wall` clock and corrects the stale sidecar call-site sentence.

## Authors

- @mmacedoeu

## Maintainers

- @mmacedoeu

## Summary

Define a standalone CLI binary (`octo-whatsapp-onboard`) and companion library (`octo-whatsapp-onboard-core`) that authenticate a CipherOcto operator against WhatsApp Web via the `whatsapp-rust` protocol crate, capture the resulting session, and write a JSON config file consumable by `octo-adapter-whatsapp` without modification. Covers QR-code linking, pair-code linking, session verification (`whoami`), and session management (list, verify, remove). Mirrors the `octo-matrix-onboard` and `octo-telegram-onboard` architectures, adapted to WhatsApp's event-driven `Bot::on_event` model.

## Dependencies

**Requires:**

- Mission 0850p: DOT WhatsApp Adapter (Implemented) — the `WhatsAppConfig` schema this tool produces, and the `WhatsAppWebAdapter` runtime methods (`start_bot`, `run_reconnect_loop`, `self_handle`)
- RFC-0850 (Networking): Deterministic Overlay Transport, §8.2 "Platform Adapter Contract"

**Optional (architectural references):**

- Mission 0850h-a: Matrix Auth Onboarding — binary+core split, clap surface, redaction layer, exit code table
- Mission 0850ab-a: Telegram Auth Onboarding — same pattern, different SDK (TDLib state machine vs. whatsapp-rust event stream)

## Design Goals

| Goal | Target                                  | Metric                                                                                                                           |
| ---- | --------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| G1   | Standalone auth without gateway         | `octo-whatsapp-onboard qr-link` exits 0 without loading adapter cdylib                                                           |
| G2   | Interactive QR pairing in terminal      | QR rendered as unicode half-block; scan completion drives `Event::Connected`                                                     |
| G3   | Pair-code linking as alternative to QR  | `octo-whatsapp-onboard pair-link --phone +15551234567` issues a 6-char code via the WhatsApp Web protocol                        |
| G4   | Config produced is adapter-compatible   | `WhatsAppConfig::validate()` passes on output JSON (or deserialize round-trip succeeds, see §"Config Output" schema compat note) |
| G5   | No plaintext secrets in CLI logs        | tracing redaction layer test passes; PII (resolved phone, custom pair code) never emitted unredacted                             |
| G6   | Exit codes distinguish failure classes  | 7 distinct exit codes (0-6) matching the matrix/telegram table                                                                   |
| G7   | Session verification without re-pairing | `whoami` works on persisted stoolap session database                                                                             |

## Motivation

### Problem Statement

WhatsApp is the second-largest CipherOcto adapter by transport priority (after Matrix), yet has zero onboarding tooling. The adapter (`octo-adapter-whatsapp`, 1746 lines, 13 unit tests) is **Implemented** (Mission 0850p) and the `WhatsAppWebAdapter::start_bot()` method already prints QR codes to stderr on `Event::PairingQrCode { code, .. }` (adapter.rs) and pair codes on `Event::PairingCode { code, .. }` (adapter.rs). However:

1. The current QR rendering goes to **stderr via `eprintln!`**, not through a structured CLI surface with exit codes, force-overwrite semantics, or atomic writes.
2. There is no `whoami` subcommand — the only way to verify a session is to start the adapter and inspect logs.
3. There is no multi-account support — operators managing multiple WhatsApp business lines have no tool to enumerate, verify, or remove sessions.
4. There is no session-meta sidecar for fast `list` — `session list` would otherwise have to start a TDLib-style client per directory.
5. The `pair_phone` / `pair_code` / `ws_url` knobs on `WhatsAppConfig` are not surfaced via CLI; operators have to hand-edit JSON.

The core insight: `WhatsAppWebAdapter::start_bot()` is **already the auth flow**. The onboard tool's job is to wrap that flow with a CLI surface (exit codes, atomic config write, redaction, subcommand dispatch) and emit a config the adapter can consume unchanged.

### Architectural Difference from Telegram/Matrix

| Aspect                    | Telegram (0850ab-a)                                                             | Matrix (0850h-a)                                                             | WhatsApp (0850p-a, this RFC)                                                                     |
| ------------------------- | ------------------------------------------------------------------------------- | ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| Auth model                | TDLib state machine (`WaitPhoneNumber` → `WaitCode` → `WaitPassword` → `Ready`) | SDK callbacks (`client.login_username`) + OIDC listener + QR rendezvous      | Event stream (`Bot::on_event` emits `PairingQrCode` / `PairingCode` / `Connected` / `LoggedOut`) |
| Secret material           | bot_token, api_hash, phone, 2FA password                                        | access_token, refresh_token, password                                        | stoolap session DB (Signal noise_key, identity_key, prekeys, signed_prekeys)                     |
| Auth modes                | 2 (bot, user)                                                                   | 4 (password, OIDC, SSO, QR)                                                  | 2 (QR link, pair-code link)                                                                      |
| Session persistence       | TDLib SQLite in `data_dir/`                                                     | Matrix session via `client.restore_session(MatrixAuth::UserSession { ... })` | stoolap DB in `session_path`                                                                     |
| Adapter restart           | Adapter re-opens `data_dir`; TDLib reloads session from disk                    | Adapter re-opens `MatrixAuth::UserSession` from JSON                         | Adapter re-opens `session_path`; whatsapp-rust reloads Signal state from stoolap                 |
| Identity extraction       | `tdlib_rs::functions::get_me()`                                                 | `client.session_meta()` + `client.session_tokens()`                          | `Event::Connected` + `device.pn` resolution (adapter.rs)                                         |
| Per-operator config knobs | api_id, api_hash, verifying_key                                                 | refresh_token, passphrase (0850h-b)                                          | pair_phone, pair_code, ws_url, groups                                                            |

**Key consequence:** WhatsApp has **no equivalent of `WaitCode`** or `WaitPassword`. There is no stdin reading in the interactive loop. The terminal loop is the QR code (operator scans with their phone) or a 6-character pair code (operator types in WhatsApp > Linked Devices). After that, the CLI blocks on the event stream until `Event::Connected` (success) or `Event::LoggedOut` (failure).

## Roles and Authorities

> **The "Nothing should be implied" rule (specification layer):** Every actor that affects correctness, security, accountability, or consensus MUST be named with a stable identifier, a defined authority scope, and a typed lifecycle. Cross-reference: RFC-0855p-b §"Roles and Authorities" (the Mission Coordinator machinery that `DomainCoordinator` specializes).

This RFC is the WhatsApp-specific instantiation of the broader physical-group onboarding pattern. It interacts with the following roles:

### R-WA-1: Operator (human)

- **Stable identifier**: filesystem user (UID), or for CI: machine identity (e.g., the `deploy@host` SSH principal)
- **Base capabilities**: run the CLI; read the QR / pair-code from terminal; type the pair-code in WhatsApp > Linked Devices; edit config files; rotate the session DB
- **Authority scope**: `pair-phone-entry`, `config-edit`, `session-rotate`
- **Who can assume**: any human (or CI) with filesystem + terminal access
- **Who can revoke**: filesystem ACLs, OS-level user management
- **Lifecycle**: `OperatorLifecycle` (out of scope for this RFC; humans are not protocol actors)
- **Future mapping**: this role is the temporary stand-in for the future `DomainCoordinator` specialization (now specified in RFC-0855p-c "DomainCoordinator Role", 2026-06-16 draft)

### R-WA-2: WhatsApp Bot Identity (the phone number)

- **Stable identifier**: `self_phone: String` (E.164, normalized digits-only at runtime), derived from `Event::Connected { device }` → `device.pn: Jid` (adapter.rs)
- **Base capabilities**: send/receive messages in joined groups; emit `Event::Connected`, `Event::Message`, `Event::LoggedOut`
- **Authority scope**: `platform-identity` (this phone number, as recognized by WhatsApp servers)
- **Who can assume**: the person who controls the SIM card; or whoever has multi-device access to the WhatsApp account
- **Who can revoke**: WhatsApp server (ban, LoggedOut), or the human controlling the SIM (logout from phone, SIM swap, factory reset)
- **Lifecycle**: `BotLifecycle` (8 states, see Lifecycle Requirements)

### R-WA-3: WhatsApp Server (Meta, off-chain, ADVERSARIAL)

- **Stable identifier**: WhatsApp's WebSocket endpoint (TLS-authenticated by Meta's CA chain; no cryptographic identity to the operator)
- **Base capabilities**: verify the noise-key handshake; deliver messages; emit `Event::PairingQrCode` / `Event::PairingCode`; signal `Event::LoggedOut`; rate-limit; ban
- **Authority scope**: `platform-server` (final authority on what the bot can do; can revoke at any time)
- **Who can assume**: Meta (the WhatsApp operator)
- **Who can revoke**: Meta
- **Lifecycle**: stateless from our perspective; persistent at Meta
- **Trust model**: ADVERSARIAL (Meta's interest is not aligned with the operator's; Meta can change the protocol, ban the bot, throttle traffic, or spy on message content)

### R-WA-4: whatsapp-rust Library (Rust crate, code dependency)

- **Stable identifier**: `whatsapp-rust` crate version (pinned in `Cargo.toml`)
- **Authority scope**: `protocol-implementation`
- **Trust model**: SEMI-TRUSTED (open-source, reviewed, but operator depends on maintainers' protocol fidelity)

### R-WA-5: Stoolap Session Database (file)

- **Stable identifier**: `session_path` (filesystem path)
- **Base capabilities**: store Signal Protocol state (noise_key, identity_key, signed_pre_key, prekeys)
- **Authority scope**: `session-storage`
- **Who can assume**: the operator (creates the dir + file)
- **Who can revoke**: the operator (deletes the file)
- **Lifecycle**: tied to the bot's pairing lifecycle
- **Trust model**: SELF (operator's own file; file permissions are the access control)

### R-WA-6: Adapter Consumer (`octo-adapter-whatsapp` at runtime)

- **Stable identifier**: the gateway process that loads the adapter cdylib
- **Authority scope**: `adapter-runtime`
- **Lifecycle**: per-gateway-process

### Out-of-scope Roles

The following are explicitly out of scope and become named "responsibility transfers":

- **Physical group membership** (who is in a WhatsApp group) — managed by WhatsApp; the adapter does not create, list, invite, or remove group members. The operator of the group (typically the bot phone number's owner, or whoever has admin rights in the WhatsApp group) is responsible.
- **Platform-level bot ban** — Meta can ban the bot phone number; the adapter cannot prevent this. Recovery is a re-pairing with a different phone (operational decision, not protocol).
- **Cross-region routing** — WhatsApp handles this server-side; the operator has no visibility.

### Role/Authority Coverage Table

| Role                  | Identifier                                                             | Authority Scope                                     | Lifecycle                                      | Source/Ref                                             |
| --------------------- | ---------------------------------------------------------------------- | --------------------------------------------------- | ---------------------------------------------- | ------------------------------------------------------ |
| Operator              | UID / SSH principal                                                    | `pair-phone-entry`, `config-edit`, `session-rotate` | `OperatorLifecycle` (out of scope)             | This RFC; future `DomainCoordinator`                   |
| WhatsApp Bot Identity | `self_phone` (E.164)                                                   | `platform-identity`                                 | `BotLifecycle` (8 states)                      | This RFC §"Lifecycle Requirements"                     |
| WhatsApp Server       | TLS endpoint                                                           | `platform-server`                                   | stateless (Meta-side)                          | This RFC; ADVERSARIAL                                  |
| whatsapp-rust crate   | `Cargo.toml` version                                                   | `protocol-implementation`                           | per crate version                              | This RFC                                               |
| Stoolap Session DB    | `session_path`                                                         | `session-storage`                                   | per bot pairing                                | This RFC                                               |
| Adapter Consumer      | gateway PID                                                            | `adapter-runtime`                                   | per process                                    | This RFC                                               |
| DomainCoordinator     | `(domain_id, public_key)` (per RFC-0855p-c §"DomainCoordinatorRecord") | `DOT/1/BIND` envelope, slash via governance         | `DomainCoordinatorLifecycle` (per RFC-0855p-c) | RFC-0855p-c (DomainCoordinator Role, 2026-06-16 draft) |
| WhatsApp Group Admin  | phone number (in WA group metadata)                                    | `group-membership` (per WA server)                  | per WA group lifetime                          | WhatsApp (platform); out of scope                      |

## Specification

### System Architecture

```mermaid
flowchart TB
    subgraph CLI["octo-whatsapp-onboard (binary)"]
        CLI_Main[main.rs]
        CLI_Qr[qr-link]
        CLI_Pair[pair-link]
        CLI_Who[whoami]
        CLI_Sess[session]
    end

    subgraph Core["octo-whatsapp-onboard-core (library)"]
        Core_Auth[qr_link.rs / pair_link.rs]
        Core_Session[session.rs — wait for Event::Connected, resolve identity]
        Core_Output[output.rs — config writer + sidecar]
        Core_Error[error.rs — error types + exit codes]
    end

    subgraph Adapter["octo-adapter-whatsapp (consumer, library dep)"]
        Adapter_Cfg[WhatsAppConfig]
        Adapter_Adapter[WhatsAppWebAdapter]
        Adapter_Events[Bot::on_event]
    end

    subgraph WASDK["whatsapp-rust (direct dep, same rev as adapter)"]
        WA_Bot[Bot::builder / Bot::run]
        WA_Events[Event enum]
    end

    subgraph Stoolap["CipherOcto/stoolap fork (session storage)"]
        Stoolap_DB[StoolapStore]
    end

    CLI_Main --> CLI_Qr
    CLI_Main --> CLI_Pair
    CLI_Main --> CLI_Who
    CLI_Main --> CLI_Sess

    CLI_Qr --> Core_Auth
    CLI_Pair --> Core_Auth
    CLI_Who --> Core_Session
    CLI_Sess --> Core_Session

    Core_Auth --> Adapter_Adapter
    Core_Auth --> Core_Output
    Core_Session --> Adapter_Adapter
    Core_Session --> Core_Output
    Core_Output --> Adapter_Cfg

    Adapter_Adapter --> WA_Bot
    Adapter_Adapter --> Stoolap_DB
    WA_Bot --> WA_Events
```

### Crate Split

The binary/core split follows the `octo-matrix-onboard` and `octo-telegram-onboard` pattern:

| Crate                        | Type   | Purpose                                        |
| ---------------------------- | ------ | ---------------------------------------------- |
| `octo-whatsapp-onboard`      | binary | CLI surface (clap), dispatches to core         |
| `octo-whatsapp-onboard-core` | lib    | Auth flows, session extraction, output writing |

**Rationale:** Same as 0850h-a / 0850ab-a. The core library is reusable by integration tests, CI scripts, and a future session-rotation daemon.

**Adapter reuse pattern:** Unlike Telegram (which reuses the adapter's `UserAuth` for user-mode decisions — adapter/auth.rs), WhatsApp reuses the **adapter's `WhatsAppWebAdapter` runtime directly**. The onboard core does not call `Bot::on_event` itself; it constructs a `WhatsAppWebAdapter`, calls `start_bot().await`, and observes identity via `self_handle()`. The QR/pair-code rendering is already done by the adapter's event handler (adapter.rs) — the CLI just needs to ensure that handler is plumbed.

**Why not bypass the adapter?** The `Bot::on_event` closure is the only sanctioned place to receive `Event::PairingQrCode` and `Event::PairingCode`. Constructing a raw `Bot::builder()` in the onboard core would reimplement the storage backend, transport factory, http client, and device-props override — and any drift from the adapter's choices would produce sessions the adapter cannot load. Reusing `WhatsAppWebAdapter::start_bot()` guarantees the session is created with the same parameters the adapter will use to load it.

### CLI Surface

```
octo-whatsapp-onboard
├── qr-link              — Render QR code in terminal, wait for phone scan
│   ├── --session-path <DIR>      (default: ~/.local/share/octo/whatsapp/default.session.db)
│   ├── --ws-url <URL>            (test/proxy; or $OCTO_WHATSAPP_WS_URL)
│   ├── --groups <ID,ID,ID>       (initial group IDs to monitor; default: empty. R2-L1: accepts digits-only `120363012345678901` OR full JID `120363012345678901@g.us`; the adapter's `group_to_jid` normalizes either form on receive. R2-L2: comma-separated; whitespace trimmed; empty entries rejected; duplicates NOT deduplicated.)
│   ├── --out <PATH>              (OutputArgs: flatten target; default: ~/.config/octo/whatsapp.json)
│   ├── --stdout                  (OutputArgs: conflicts_with out)
│   ├── --force                   (OutputArgs: requires out)
│   ├── --timeout <SECS>          (default: 300, how long to wait for Event::Connected)
│   └── --verbose                 (DEBUG-level tracing)
│
├── pair-link            — Issue a 6-character pair code via the WhatsApp Web protocol
│   ├── --session-path <DIR>      (default: ~/.local/share/octo/whatsapp/default.session.db)
│   ├── --phone <E164>            (required; or $OCTO_WHATSAPP_PHONE; e.g. +15551234567)
│   ├── --pair-code <CODE>        (optional custom code; or $OCTO_WHATSAPP_PAIR_CODE)
│   ├── --ws-url <URL>            (test/proxy; or $OCTO_WHATSAPP_WS_URL)
│   ├── --groups <ID,ID,ID>       (as qr-link; same parsing rules per R2-L1/R2-L2)
│   ├── --out <PATH>              (OutputArgs: flatten target; same defaults)
│   ├── --stdout                  (OutputArgs: conflicts_with out)
│   ├── --force                   (OutputArgs: requires out)
│   ├── --timeout <SECS>          (default: 300)
│   └── --verbose
│
├── whoami               — Verify existing session (30s hardcoded timeout per R5-H2; R8-L1)
│   ├── --config <PATH>           (load WhatsAppConfig JSON)
│   └── --verbose
│   # Future: --store <PATH> for multi-account session store (Phase 2)
│
├── session
│   ├── list                     — Show known session databases
│   │   └── --base-dir <DIR>     (default: ~/.local/share/octo/whatsapp/)
│   ├── verify <DB-PATH>         — Check if a session DB has a valid Signal session
│   └── remove <DB-PATH>         — Delete a session DB (with confirmation)
│
└── version
```

**Subcommand naming rationale:** `qr-link` and `pair-link` (verb form) are preferred over `login qr` / `login pair` (noun form, Matrix-style) because WhatsApp has only two modes and the verb form is more discoverable for an operator who doesn't know which mode to pick. The verb names are consistent with the `run_*` functions in `modes/` (`qr_link::run`, `pair_link::run`).

### Auth Flow: qr-link

```mermaid
sequenceDiagram
    participant Op as Operator
    participant CLI as octo-whatsapp-onboard
    participant Adapter as WhatsAppWebAdapter<br/>(incl. Bot + on_event)
    participant WA as WhatsApp Web
    participant SP as StoolapStore

    Op->>CLI: qr-link --session-path DIR --out CONFIG
    CLI->>CLI: Validate inputs (session_path dir created mode 0700)
    CLI->>CLI: Build WhatsAppConfig stub { session_path, groups, ... }
    CLI->>Adapter: WhatsAppWebAdapter::new(config)
    CLI->>Adapter: start_bot()
    Adapter->>SP: StoolapStore::new(session_path) (init schema)
    Adapter->>Adapter: builder.build().await
    Adapter->>Adapter: bot.run().await → BotHandle
    Adapter->>WA: WS connect + noise handshake
    WA-->>Adapter: Event::PairingQrCode { code, .. }
    Adapter->>CLI: eprintln QR (unicode half-block via qrcode crate; via on_event closure)
    Op->>Op: Open WhatsApp > Linked Devices > Link a Device
    Op->>WA: Scan QR code
    WA-->>Adapter: Event::Connected
    Adapter->>SP: Persist device.pn (signal identity)
    Adapter->>Adapter: Resolve self_phone from device snapshot
    Adapter-->>CLI: tracing::info "resolved bot identity: +{user_part}" (via on_event closure)
    CLI->>Adapter: self_handle() → Some("15551234567")
    CLI->>CLI: (1) write_sidecar (2) build final WhatsAppConfig { session_path, groups, ... } (R6-M1: sidecar first)
    CLI->>CLI: (3) Atomic write (tempfile + persist, mode 0600)
    CLI->>CLI: Print: "Authenticated as +1 555 123 4567 (session: DIR)"
    CLI-->>Op: Exit 0
```

**Key design decisions:**

1. **No stdin reading.** Unlike TDLib (which prompts for code/2FA), WhatsApp's `Event::PairingQrCode` carries the full QR payload in one event. The operator scans with their phone; the CLI blocks on the event stream. `--timeout` (default 300s) bounds the wait.

2. **Identity resolution.** After `Event::Connected`, the adapter's `Event::Connected` handler (adapter.rs) resolves `self_phone` from the device snapshot. The onboard core's `whoami` / `start` logic calls `adapter.self_handle()` and **polls it on a 250ms interval** (see §"Algorithms") until the `Option<String>` is `Some`. The polling is bounded by `--timeout` (default 300s) and is acceptable because the wait is operator-driven (typically 2-30s), not latency-sensitive.

3. **Pairing vs. Ready distinction.** `Event::Connected` is NOT the same as "ready to send messages." It means the noise-key handshake completed and the session is persisted. The adapter's `health_check()` returns `Ok(())` only when `bot_handle.is_some()`. The onboard tool's "ready" state is `self_handle().is_some()`, which the adapter's event handler populates after persistence.

4. **Config fields the operator does not set.** The CLI does not ask for `api_id` / `api_hash` (Telegram-only) or `verifying_key` (Telegram-only). WhatsApp's `WhatsAppConfig` schema has no such fields. The CLI captures `session_path`, `groups`, and (for pair-link) `pair_phone` / `pair_code`.

5. **WS URL for tests.** The `--ws-url` flag matches the adapter's `WhatsAppConfig::ws_url` (adapter.rs). For CI, operators set it to a test WebSocket (e.g., `ws://localhost:8080`); the adapter's transport factory honors the override (adapter.rs). Same env-var-or-flag pattern as Telegram.

### Auth Flow: pair-link

```mermaid
sequenceDiagram
    participant Op as Operator
    participant CLI as octo-whatsapp-onboard
    participant Adapter as WhatsAppWebAdapter<br/>(incl. Bot + on_event)
    participant WA as WhatsApp Web

    Op->>CLI: pair-link --phone +15551234567 --out CONFIG
    CLI->>CLI: Validate phone (E.164, digits-only after +) + session_path dir created mode 0700 (R13-L1: same as qr-link; the validation step was on qr-link line 196 but missing from pair-link after R6-M2 refactor)
    CLI->>Adapter: WhatsAppWebAdapter::new(config with pair_phone)
    CLI->>Adapter: start_bot()
    Adapter->>Adapter: builder.with_pair_code(PairCodeOptions { phone_number, custom_code, .. })
    Adapter->>WA: Request pair code
    WA-->>Adapter: Event::PairingCode { code: "ABCD-EFGH", .. }
    Adapter->>CLI: eprintln "WhatsApp pair code: ABCD-EFGH" (via on_event closure)
    Op->>Op: Open WhatsApp > Linked Devices > Link with phone number
    Op->>WA: Enter code "ABCD-EFGH"
    WA-->>Adapter: Event::Connected
    Adapter->>Adapter: resolve device.pn → self_phone (via on_event closure)
    CLI->>Adapter: self_handle() → Some("15551234567")
    CLI->>CLI: (1) write_sidecar (2) build final config, atomic write (R6-M1: sidecar first)
    CLI-->>Op: Exit 0
```

**Key design decisions:**

1. **Phone validation.** E.164 format: `+` followed by 7-15 digits. The CLI rejects `--phone 5551234` (no `+`) and `--phone +0123456789` (leading 0 after `+`) with exit code 5 (bad config). Validation is identical to the adapter's `normalize_phone` (adapter.rs) plus a length check.

2. **Custom pair code.** If `--pair-code` is provided, it's passed to `PairCodeOptions::custom_code` (adapter.rs). The CLI never logs the custom code (it's a secret the operator chose). R14-L1: the earlier claim "redacted in the output JSON when `--verbose` is set" was wrong; R3-L1 already established that the current adapter does NOT log the custom code anywhere (only the auto-generated path eprintlns), so there is nothing to redact. The custom code is **never visible in the terminal at any point**.

3. **Pair code redaction.** The auto-generated pair code is **not a secret** (it's time-limited and the operator's choice whether to display it on a shared screen), but the **custom pair code is** (it's operator-chosen and may be reused). The CLI distinguishes the two in the redaction layer.

### Session Extraction

After `Event::Connected`, the core library captures identity from the adapter:

```rust
// R1-C2: does NOT derive Serialize/Deserialize. The custom pair code
// (operator-typed) is intentionally NOT a field here — it is passed
// only to pair_link::run() and dropped on success. The on-disk
// session_meta.json and WhatsAppConfig never see it. This mirrors
// octo-matrix-onboard-core::Session making access_token private
// (crates/octo-matrix-onboard-core/src/lib.rs:80) and exposing it
// only via to_disk_json(). A `pub pair_code: Option<String>` field
// with a "never serialized" comment is a security smell: a
// serde_json::to_string or format!("{:#?}", session) would leak
// the operator-typed code.
#[derive(Debug, Clone)]
pub struct WhatsAppSession {
    /// Bot's own phone number, resolved from device.pn on Event::Connected
    /// (adapter.rs:228-236). E.164 digits-only, e.g., "15551234567".
    /// None if the device snapshot wasn't yet persisted when whoami ran.
    pub self_phone: Option<String>,
    /// Path to stoolap session database.
    pub session_path: PathBuf,
    /// Group JIDs the operator configured at link time. Mirrored into
    /// WhatsAppConfig::groups so the adapter picks them up unchanged.
    pub groups: Vec<String>,
    /// Pair phone (only populated by pair-link, omitted from qr-link output).
    pub pair_phone: Option<String>,
}
```

**Difference from Telegram/Matrix:**

- **Telegram:** identity via `tdlib_rs::functions::get_me()` → `user_id`, `username`. Session is the `data_dir` database (TDLib SQLite).
- **Matrix:** identity via `client.session_meta()` → `user_id`, `device_id`. Session is the `access_token` / `refresh_token` pair, plus the homeserver.
- **WhatsApp:** identity via `device.pn` resolved on `Event::Connected` → `self_phone` (digits-only). Session is the stoolap Signal store (noise_key, identity_key, prekeys, etc.). **No user-visible `user_id`** — WhatsApp does not assign a numeric user ID like Telegram; phone number is the canonical identifier, and it's only known to the bot itself.

### Config Output

The tool writes a `WhatsAppConfig`-compatible JSON file (R2-C2: `pair_code` is **never** present on disk — the field was removed from the in-memory `WhatsAppSession` in R1-C2; `ws_url` and `pair_phone` are present only when set):

```json
{
  "session_path": "/home/user/.local/share/octo/whatsapp/default.session.db",
  "groups": ["120363012345678901@g.us"]
}
```

For `pair-link`:

```json
{
  "session_path": "/home/user/.local/share/octo/whatsapp/default.session.db",
  "groups": [],
  "pair_phone": "15551234567"
}
```

**Schema compatibility note (R1-H3):** `WhatsAppConfig` (adapter.rs) does not currently have a `validate()` method, only `serde::Deserialize`. The CLI round-trips via **adapter instantiation in unit tests** (load config → `WhatsAppWebAdapter::new(config)` → `start_bot()` short-circuits on missing DB) AND a fast pre-flight `serde_json::from_slice::<WhatsAppConfig>(...)` deserialize check before the instantiation. A `WhatsAppConfig::validate()` method analogous to `TelegramConfig::validate()` (config.rs) is added to the adapter in the same PR (this §"Config Output" section).

**File permissions:** Mode 0600 on Unix. Same atomic-write pattern as `octo-matrix-onboard` and `octo-telegram-onboard` (`tempfile::NamedTempFile` + `persist`).

### Error Types

```rust
pub enum OnboardError {
    Generic(anyhow::Error),              // exit 1
    AuthRejected(String),                // exit 2 — Event::LoggedOut, link rejected
    Unreachable(String),                 // exit 3 — WebSocket connect fail, DNS
    Cancelled(String),                   // exit 4 — timeout, Ctrl-C, stdin EOF (if any)
    BadConfig(String),                   // exit 5 — unwritable path, invalid phone format
    RateLimited(String),                 // exit 6 — WhatsApp backoff (rare; protocol-level)
    SessionExpired(String),              // exit 7 — Event::LoggedOut after a successful link
}
```

Seven exit codes (0-7), **one more than the matrix/telegram table** (which has 0-6). The extra code (`7 = SessionExpired`) distinguishes "the link was successful but the device was later logged out elsewhere" from "the link was rejected outright" (code 2). This matters because the operator's recovery is different: code 2 means "check phone, retry" while code 7 means "phone lost the session, re-link required." `whoami` emits code 7 when the persisted session no longer authenticates.

This is the **first deviation from the matrix/telegram exit code table** in the project's auth-onboarding series. The deviation is justified by WhatsApp's event-driven model: the adapter receives `Event::LoggedOut` for both "link rejected" and "session expired" — the same event in different contexts. A single exit code would conflate them.

### Logging & Redaction

Same pattern as `octo-matrix-onboard` (logging.rs) and `octo-telegram-onboard` (logging.rs:REDACT_KEYS):

- `tracing-subscriber` with a custom `Layer` that redacts fields named `session_path`, `pair_phone`, `pair_code`, `ws_url`, `access_token` (none of these are emitted by the WhatsApp adapter, but the redaction layer must cover them in case future fields leak), and the Signal Protocol key fields (`noise_key`, `identity_key`, `signed_pre_key`, `prekey`, `sender_key`) if any are emitted by a future adapter change. **R3-H1: `pn` is REMOVED from the redaction list** — the device's own phone number (`wacore::store::Device.pn`) is the same value as `self_phone`, which is explicitly logged with a `+E164` prefix and is **not** a secret (it's the operator's own phone, displayed by WhatsApp in the linked devices list). The substring-match redaction would have caught the `pn` field name in the existing log message at adapter.rs (`"resolved bot identity: +{user_part}"`), over-redacting the very log line that confirms the link succeeded.
- **Auto-generated pair codes** (from `Event::PairingCode`) are printed to stderr via the adapter's `eprintln!` (adapter.rs) — operator's intended display; NOT redacted because the eprintln path bypasses the tracing layer.
- **Custom pair codes** (operator-supplied via `--pair-code` or `$OCTO_WHATSAPP_PAIR_CODE`) are passed to `PairCodeOptions::custom_code` (adapter.rs). R3-L1: the current adapter does NOT log the custom code anywhere (only the auto-generated path eprintlns), so there is nothing to redact. If a future adapter change adds `tracing::debug!` for the custom code, the redaction layer's `pair_code` key catches it. The custom code is **never visible in the terminal at any point**.
- The resolved `self_phone` (from `Event::Connected`) is logged with a `+E164` prefix and is **not** a secret (it's the bot's own phone, displayed by WhatsApp in the linked devices list).
- Identity fields (`self_phone`, `session_path`, `groups`) are safe to log.
- `--verbose` enables DEBUG level; PII stays redacted at every level.

### Data Directory Layout

```
~/.local/share/octo/whatsapp/
├── default.session.db          # default stoolap session DB
├── business1.session.db        # operator-specified --session-path
├── business2.session.db
└── ...

~/.config/octo/
└── whatsapp.json               # WhatsAppConfig (mode 0600)
```

The `session_path` is the **path to the stoolap database file itself**, not a containing directory. The stoolap store is a single-file database (CipherOcto fork, `feat/blockchain-sql` branch). Operators managing multiple accounts use distinct `--session-path` values.

The `session list` subcommand scans the `~/.local/share/octo/whatsapp/` base directory. See §"Session Management" for the sidecar fast-path and bot-startup fallback details. (R6-L1: removed duplicate sentence; the §"Session Management" section is the canonical location.)

### RFC-0008 Execution Class Mapping

| Operation                          | Class | Rationale                                                              |
| ---------------------------------- | ----- | ---------------------------------------------------------------------- |
| CLI arg parsing                    | A     | Deterministic string matching                                          |
| Stoolap database open              | A     | Deterministic file open + schema init                                  |
| WebSocket connect                  | B     | Network I/O — same input may produce different transient errors        |
| QR rendering                       | A     | Pure formatting (qrcode crate)                                         |
| Event::Connected wait              | B     | External service (WhatsApp Web) — observable but not under CLI control |
| Identity resolution from device.pn | A     | Pure in-memory read of the persisted device record                     |
| Config JSON serialization          | A     | Deterministic serde output                                             |
| File write (atomic rename)         | A     | Deterministic filesystem operation                                     |
| Session verification               | B     | WebSocket connect + identity resolution                                |

All operations are Class A or B. No probabilistic operations.

### Data Structures

```rust
// octo-whatsapp-onboard-core/src/lib.rs

/// CLI input for qr-link (subset of WhatsAppConfig; pair_code / pair_phone omitted).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct QrLinkArgs {
    pub session_path: PathBuf,
    pub groups: Vec<String>,
    pub ws_url: Option<String>,
    pub timeout_secs: u64,
}

/// CLI input for pair-link.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct PairLinkArgs {
    pub session_path: PathBuf,
    pub phone: String,                  // E.164
    pub custom_code: Option<String>,    // R1-M3: matches SDK's PairCodeOptions::custom_code
    pub groups: Vec<String>,
    pub ws_url: Option<String>,
    pub timeout_secs: u64,
}

/// Captured session after a successful Event::Connected.
/// R1-C2: does NOT derive Serialize/Deserialize (see the longer docstring
/// at line ~271 in §"Session Extraction"). The custom pair code is not a
/// field; it lives only in the pair_link::run() local scope.
#[derive(Debug, Clone)]
pub struct WhatsAppSession {
    pub self_phone: Option<String>,
    pub session_path: PathBuf,
    pub groups: Vec<String>,
    pub pair_phone: Option<String>,
}

/// Session info for session list/verify.
pub struct SessionInfo {
    pub session_path: PathBuf,
    pub self_phone: Option<String>,
    pub is_valid: bool,
    pub last_linked_at: Option<String>,  // R10-L1: was Option<chrono::DateTime<chrono::Utc>>; the sidecar JSON is a String
}
```

### Algorithms

**Wait for Event::Connected (core/qr_link.rs and core/pair_link.rs):**

The onboard core reuses `WhatsAppWebAdapter::start_bot()` to launch the bot, but the **identity observation** is custom to the onboard tool. The adapter's existing `Event::Connected` handler populates `self_phone` (adapter.rs), but the CLI needs to know **when** that happens. The algorithm:

```rust
// R3-C2: the binary converts CoreError to OnboardError via this From impl
// (defined in the binary, not the core — the core stays free of clap types).
// The mapping is 1-to-1 and stable.
impl From<CoreError> for OnboardError {
    fn from(e: CoreError) -> Self {
        match e {
            CoreError::Adapter { source } => OnboardError::Generic(source),
            CoreError::ClientBuild => OnboardError::Unreachable("client build failed".into()),
            CoreError::InvalidPhone { value, reason } => {
                OnboardError::BadConfig(format!("invalid phone {value:?}: {reason}"))
            }
            CoreError::InvalidSessionPath { path, reason } => {
                OnboardError::BadConfig(format!("invalid session_path {:?}: {}", path, reason))
            }
            CoreError::Parse { path, source } => {
                OnboardError::BadConfig(format!("parse {:?}: {}", path, source))
            }
            CoreError::Read { path, source } => {
                OnboardError::BadConfig(format!("read {:?}: {}", path, source))
            }
            CoreError::SessionExpired => {
                OnboardError::SessionExpired("Event::LoggedOut after a successful link".into())
            }
            CoreError::Timeout { secs } => {
                OnboardError::Cancelled(format!("timed out after {secs}s waiting for Event::Connected"))
            }
        }
    }
}

// R2-M3: returns CoreError (not OnboardError — the core lib and binary
// have separate error enums; the binary converts via From<CoreError>).
// R3-M1: after self_handle() returns Some, re-verify after a 100ms grace
// period. The race window (Event::Connected → device.pn resolution vs.
// Event::LoggedOut → bot_handle = None) is ~10-100ms in practice. If
// the re-verify finds self_handle() is None or bot_handle is None,
// the link was unlinked mid-handshake: treat as Event::LoggedOut.
// R4-C1: use adapter.health_check() (existing method) instead of the
// non-existent adapter.bot_handle_is_alive(). health_check() returns
// Ok(()) iff bot_handle.is_some() (verified at octo-adapter-whatsapp/
// src/adapter.rs:438-445), which is the semantic we want.
async fn wait_for_connected(adapter: &WhatsAppWebAdapter, timeout: Duration) -> Result<String, CoreError> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(phone) = adapter.self_handle() {
            // Re-verify after grace period (catches the Connected→LoggedOut race)
            tokio::time::sleep(Duration::from_millis(POST_CONNECT_GRACE_MS)).await;
            if adapter.health_check().await.is_ok() && adapter.self_handle().is_some() {
                return Ok(phone);
            }
            return Err(CoreError::SessionExpired);
        }
        if Instant::now() >= deadline {
            return Err(CoreError::Timeout { secs: timeout.as_secs() });
        }
        // Poll every 250ms — coarse-grained; Event::Connected is a
        // single-shot event so the wakeup latency is bounded by
        // the adapter's own `Event::Connected` handler latency
        // (which resolves device.pn in <100ms in practice).
        tokio::time::sleep(Duration::from_millis(POLL_INTERVAL_MS)).await;
    }
}
```

**Why polling and not Notify?** The adapter's `self_phone` field is a `parking_lot::Mutex<Option<String>>` — there is no signal exposed. Adding a `Notify` to the adapter is out of scope for this mission (it would be a one-line change to the adapter, but cross-crate refactors during an auth-onboarding mission are a high-risk / low-reward change). A 250ms polling loop is acceptable because the wait is bounded by the operator's scan latency (typically 2-10s), not by polling granularity.

**Wait for health (R7-H1):** `wait_for_health` is the same shape as `wait_for_connected` but returns `Result<(), CoreError>` (no phone-number resolution). Used by `session list` fallback (RFC §"Session Management") and `whoami`'s quick health probe path.

```rust
// R7-H1: same constants as wait_for_connected (POLL_INTERVAL_MS,
// POST_CONNECT_GRACE_MS). Returns () because session list only
// needs is_valid: bool, not the phone number.
async fn wait_for_health(adapter: &WhatsAppWebAdapter, timeout: Duration) -> Result<(), CoreError> {
    let deadline = Instant::now() + timeout;
    loop {
        if adapter.health_check().await.is_ok() {
            // Re-verify after grace period (catches the Connected→LoggedOut race)
            tokio::time::sleep(Duration::from_millis(POST_CONNECT_GRACE_MS)).await;
            if adapter.health_check().await.is_ok() {
                return Ok(());
            }
            return Err(CoreError::SessionExpired);
        }
        if Instant::now() >= deadline {
            return Err(CoreError::Timeout { secs: timeout.as_secs() });
        }
        tokio::time::sleep(Duration::from_millis(POLL_INTERVAL_MS)).await;
    }
}
```

**Alternative considered (R0-L0):** Add a `tokio::sync::watch::Receiver<Option<String>>` to `WhatsAppWebAdapter` that fires on `Event::Connected`. **Rejected** because the polling loop is sufficient (4 polls/second) and avoids cross-crate ABI changes during the auth-onboarding mission. If a future mission adds high-frequency health checks, the watch channel can be introduced then.

**Identity extraction from Event::Connected:**

The adapter's existing handler (adapter.rs) already does the work:

```rust
Event::Connected(_) => {
    let device = client.persistence_manager().get_device_snapshot().await;
    if let Some(ref pn) = device.pn {
        let pn_str = pn.to_string();
        let user_part = pn_str.split_once('@').map(|(u, _)| u).unwrap_or(&pn_str);
        let digits = Self::normalize_phone(user_part);
        if !digits.is_empty() {
            *self_phone.lock() = Some(digits);
            tracing::info!("resolved bot identity: +{user_part}");
        }
    }
}
```

The onboard core's `wait_for_connected` polls `adapter.self_handle()` until the `Option<String>` is `Some`. No additional handshake is needed.

**Sidecar writing:**

After successful link, the CLI writes `session_meta.json` alongside the stoolap DB:

```json
{
  "self_phone": "15551234567",
  "linked_at": "2026-06-12T10:30:00Z",
  "mode": "qr-link",
  "groups": ["120363012345678901@g.us"]
}
```

The `linked_at` field is written by `crate::time::format_rfc3339_secs(epoch_secs)` (R4-H2 / R3-H2: hand-rolled date arithmetic over a canonical `octo_time::wall` clock read, to avoid pulling in `chrono` as a direct dep — `chrono` is a transitive dep via the adapter, but using it directly would create a circular-import risk. See `crates/octo-whatsapp-onboard-core/src/time.rs` for the helper. R4-L2: the helper is renamed from `format_rfc3339_now` to `format_rfc3339_secs(epoch_secs: u64) -> String` to match the matrix-onboard's `octo-matrix-onboard/src/logging.rs` pattern; takes an explicit epoch-seconds arg, returns the 20-char no-subsec format. The output is **RFC 3339 UTC with no sub-second precision** (`YYYY-MM-DDTHH:MM:SSZ`, 20 characters wide). For the sidecar's `linked_at`, the call site calls `now_as_rfc3339_secs()`, which reads the canonical clock and formats through `format_rfc3339_secs`. The format is unit-test-pinned to prevent drift to SQLite-style or epoch-seconds. The `mode` field is `"qr-link"` or `"pair-link"`. The `groups` field is the operator-supplied list, so `session list` can display it without a bot startup.)

**Config serialization:**

The on-disk config is built field-by-field in a `serde_json::Map` (mirroring `octo-matrix-onboard-core/src/lib.rs`):

```rust
// R2-C1: method on WhatsAppSession (matches octo-matrix-onboard-core::Session
// pattern at crates/octo-matrix-onboard-core/src/lib.rs:161).
pub fn to_disk_json(&self) -> serde_json::Value {
    let mut map = serde_json::Map::with_capacity(5);
    map.insert("session_path".to_string(),
               serde_json::Value::String(self.session_path.to_string_lossy().into()));
    if !self.groups.is_empty() {
        map.insert("groups".to_string(),
                   serde_json::Value::Array(self.groups.iter()
                       .map(|g| serde_json::Value::String(g.clone())).collect()));
    }
    if let Some(ref pp) = self.pair_phone {
        map.insert("pair_phone".to_string(),
                   serde_json::Value::String(pp.clone()));
    }
    // ws_url is omitted (None) — adapter default is None
    serde_json::Value::Object(map)
}
```

The on-disk shape is a strict subset of `WhatsAppConfig` (no `pair_code` is ever written; `ws_url` is omitted when None to match the adapter's `#[serde(default)]` behavior on Option fields). `serde_json::from_slice::<WhatsAppConfig>(...)` round-trips successfully.

### Determinism Requirements

All CLI-side operations are deterministic given the same inputs and stoolap session state. The CLI does not introduce randomness. Two non-CLI-side sources of variability exist (R1-M4): (1) the WhatsApp Web **server** generates the auto-displayed pair code for `pair-link` (printed to stderr for operator entry — this is operator-visible randomness, but it comes from the protocol, not the CLI); (2) whatsapp-rust's internal protocol nonces (transparent to the CLI).

### Error Handling

| Event                                       | CLI Action                                                     | Exit Code |
| ------------------------------------------- | -------------------------------------------------------------- | --------- |
| `Event::PairingQrCode { code, .. }`         | Render QR to stderr (eprintln)                                 | —         |
| `Event::PairingCode { code, .. }`           | Print code to stderr                                           | —         |
| `Event::Connected`                          | Set `self_phone`, wait_for_connected returns                   | —         |
| `Event::LoggedOut` (during link)            | Print error, exit                                              | 2         |
| `Event::LoggedOut` (during whoami)          | Print "session expired", exit                                  | 7         |
| `Event::StreamError`                        | tracing::error, do not exit (adapter's reconnect loop handles) | —         |
| `MaxRetries` exceeded                       | tracing::error, exit                                           | 3         |
| WebSocket connect fail                      | Print error, exit                                              | 3         |
| --timeout elapsed                           | Print error, exit                                              | 4         |
| Ctrl-C during wait                          | tokio::signal::ctrl_c() → exit                                 | 4         |
| session_path unwritable                     | Print error, exit                                              | 5         |
| Config file exists, no --force              | Print error, exit                                              | 5         |
| Invalid --phone (no +, leading 0, etc.)     | Print error, exit                                              | 5         |
| Invalid --session-path (parent dir missing) | Print error, exit                                              | 5         |
| stoolap schema init failure                 | Print error, exit                                              | 5         |
| Custom pair code rejected by WhatsApp       | Print error, exit                                              | 2         |

### whoami Session Verification

The `whoami` subcommand loads a config JSON, creates a `WhatsAppWebAdapter` against the configured `session_path`, and waits for `self_handle()` to populate.

**Expired session handling:** If the persisted stoolap session is expired (e.g., user logged out from their phone, or the device was unlinked), the adapter receives `Event::LoggedOut` and `self_handle()` returns `None` indefinitely. The `whoami` subcommand waits up to 10s for `self_handle()`. If `None` after 10s, it prints "Session expired or invalid" and exits with code 7 (`SessionExpired`). This is a read-only check — `whoami` does not drive re-linking.

**`session verify <DB-PATH>` vs `whoami --config <PATH>`:** `whoami` loads a config JSON (which points at a `session_path`); `session verify` operates on a bare DB path. Both internally create a `WhatsAppWebAdapter` against the DB and check `self_handle()`. The difference is the input surface: `whoami` is for "verify the config the CLI just wrote" (CI use case), `session verify` is for "audit a specific DB on disk" (operator use case).

### Session Management

`session list` scans `~/.local/share/octo/whatsapp/` (configurable via `--base-dir`) and prints one line per account:

```
SESSION_PATH                                    SELF_PHONE     LINKED_AT            VALID
/home/user/.local/share/octo/whatsapp/default.session.db  +15551234567  2026-06-12T10:30:00Z  yes
/home/user/.local/share/octo/whatsapp/business1.session.db  +15559998888  2026-06-11T14:22:00Z  yes
/home/user/.local/share/octo/whatsapp/old.session.db        <unknown>      <unknown>            no (expired)
```

**Implementation:** For each `*.session.db` file in the base dir, the tool first checks for a `session_meta.json` sidecar file (written by `qr-link`/`pair-link` alongside the stoolap DB). If the sidecar exists, it reads `self_phone`, `linked_at`, `mode`, `groups` directly (fast, no bot startup needed). If no sidecar exists, it creates a temporary `WhatsAppWebAdapter` against the DB, calls `wait_for_health(adapter, Duration::from_secs(SESSION_LIST_HEALTH_TIMEOUT_SECS))` (R6-H2: use the shared helper, do not inline-poll. R7-M2: `SESSION_LIST_HEALTH_TIMEOUT_SECS = 5` constant, shared with the mission AC. The 5s is a fallback-path timeout, not an operator-tunable knob.), and prints the result.

`session verify <DB-PATH>` checks if a specific stoolap database has a valid Signal session (same `self_handle()` check, no fallback to a sidecar). `session remove <DB-PATH>` deletes a database file after confirmation.

### Lifecycle Requirements

> **Required for stateful actors (RFC-0000-template v1.3).** The WhatsApp bot identity has a non-trivial lifecycle that affects the CLI's behavior and the adapter's runtime semantics.

#### 1. BotLifecycle state machine

The bot identity transitions through 8 states over its operational lifetime. The state is observable to the adapter via the `Event` stream and inferable by the CLI via the sidecar + DB inspection.

```mermaid
stateDiagram-v2
    [*] --> Unpaired
    Unpaired --> Pairing: qr-link or pair-link invoked
    Pairing --> Paired: Event::PairingQrCode or Event::PairingCode
    Paired --> Connected: Event::Connected + device.pn resolved
    Paired --> LoggedOut: Event::LoggedOut mid-link
    Connected --> Disconnected: WS transport lost
    Disconnected --> Connected: WS re-established within grace
    Disconnected --> LoggedOut: grace exceeded
    Connected --> Banned: platform-side ban (StreamError pattern)
    Connected --> Replaced: new device paired (multi-device logout)
    LoggedOut --> Unpaired: operator restarts CLI
    Banned --> Unpaired: operator uses different phone (recovery)
    Replaced --> Unpaired: operator restarts CLI
    Unpaired --> [*]
```

#### 2. BotLifecycle transition table

| From         | To           | Trigger                                             | Deterministic?          | Side Effects                                                    | Signing                    |
| ------------ | ------------ | --------------------------------------------------- | ----------------------- | --------------------------------------------------------------- | -------------------------- |
| Unpaired     | Pairing      | CLI invoked (`qr-link` / `pair-link`)               | Yes (operator decision) | WS handshake begins; stoolap DB init                            | n/a                        |
| Pairing      | Paired       | `Event::PairingQrCode` or `Event::PairingCode`      | Yes (event stream)      | QR rendered / pair code displayed                               | Noise handshake            |
| Paired       | Connected    | `Event::Connected` + `device.pn` resolved           | Yes                     | Adapter emits `Event::Connected`; sidecar written               | Signal session established |
| Paired       | LoggedOut    | `Event::LoggedOut` mid-link                         | Yes                     | CLI exits 2; no sidecar written                                 | n/a                        |
| Connected    | Disconnected | WS transport lost                                   | Yes (network event)     | Adapter logs warning; reconnect logic engages                   | n/a                        |
| Disconnected | Connected    | WS re-established within 100ms grace (R3-M1)        | Yes                     | Adapter resumes normal operation                                | New session                |
| Disconnected | LoggedOut    | Grace period exceeded                               | Yes                     | CLI exits 2 on next interaction; adapter marked invalid         | n/a                        |
| Connected    | Banned       | Platform-side ban (`Event::StreamError` exhaustion) | Yes (event exhaustion)  | Adapter cannot recover; CLI must reconnect with different phone | n/a                        |
| Connected    | Replaced     | New device paired (multi-device logout)             | Yes                     | Adapter sees `Event::StreamError` or `Event::LoggedOut`         | n/a                        |
| LoggedOut    | Unpaired     | Operator restarts CLI                               | Yes (operator decision) | New pairing possible                                            | n/a                        |

#### 3. Liveness check

- **Heartbeat to WhatsApp server**: implicit (the WS transport's keep-alive). whatsapp-rust handles this; the adapter does not directly implement heartbeats.
- **CLI-side liveness check**: not applicable (the CLI is interactive and blocks on the event stream).
- **Adapter-side liveness check**: `health_check()` method (used by `whoami`); returns `Ok(())` if `bot_handle.is_some()` and the WS is open.
- **Sidecar staleness check**: sidecar's `linked_at` is compared to the stoolap DB's last-modified time; if the DB is newer, the sidecar is regenerated on next `session list`.

#### 4. Recovery semantics

- **`LoggedOut` mid-link**: CLI exits 2, no sidecar written. The stoolap DB is left in its `init_schema`-only state. Operator must delete the DB (`session remove`) and re-pair from `Unpaired`.
- **`Disconnected` with grace period exceeded**: same as `LoggedOut` from the operator's perspective. The adapter cannot reconnect on its own; operator intervention required.
- **`Banned`**: cannot recover. Operator must use a different phone number and create a new session DB. The old DB is a record of the ban but not usable.
- **`Replaced`**: same as `Banned` from the adapter's perspective. A new device has taken over the bot identity.

#### 5. Time bounds

- **Pair code TTL**: 60 seconds (WhatsApp protocol limit).
- **Post-connect grace period**: 100ms (`POST_CONNECT_GRACE_MS`, R4-H2). Window during which `Event::Connected → Event::LoggedOut` is treated as a transient race, not a hard failure.
- **Whoami timeout**: 30s (`WHOAMI_TIMEOUT_SECS`, R8-H1). Hard cap on the `whoami` subcommand's runtime.
- **Session list health timeout**: 5s (`SESSION_LIST_HEALTH_TIMEOUT_SECS`, R7-M2). Fallback timeout when the sidecar fast path is unavailable.
- **Reconnect grace period**: defined by whatsapp-rust's internal reconnect logic (not specified here; the adapter does not override).

## Performance Targets

| Metric               | Target                                                                                                                                                       | Notes                                                                                                                                                                                                                                                                                                                                                                                  |
| -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| qr-link latency      | <2s + operator time                                                                                                                                          | WS handshake + QR render (operator scan typically 2-10s)                                                                                                                                                                                                                                                                                                                               |
| pair-link latency    | <1s + operator time                                                                                                                                          | WS handshake + code display (operator entry typically 5-15s)                                                                                                                                                                                                                                                                                                                           |
| whoami latency       | <10s (R4-L1)                                                                                                                                                 | Load config, **connect to WhatsApp via WebSocket**, noise-key handshake, identity resolution. Not a "load and check" semantic — the whoami flow re-establishes the session because the adapter does not expose a "read device.pn without starting the bot" method. A future mission could add `WhatsAppWebAdapter::read_device_pn() -> Option<String>` for a <100ms pure-local whoami. |
| session list latency | <100ms (sidecar) / <5s (fallback)                                                                                                                            | Sidecar fast path is the default; fallback is rare                                                                                                                                                                                                                                                                                                                                     |
| Binary size          | <20 MB stripped (R1-L2: stretch target, not enforced; actual size depends on `whatsapp-rust` + `wacore` + `waproto` feature flags; tracked but not blocking) | whatsapp-rust + wacore are heavier than matrix-sdk; lean features                                                                                                                                                                                                                                                                                                                      |
| Config write         | <100ms                                                                                                                                                       | Atomic JSON write                                                                                                                                                                                                                                                                                                                                                                      |

## Implicit Assumptions Audit

> **The "Nothing should be implied" rule (validation layer):** Every assumption the design relies on that is not enforced by types, runtime validation, or test coverage MUST be listed here. Cross-reference: RFC-0000-template v1.3 §Implicit Assumptions Audit; RFC-0855p-b §"Implicit Assumptions Audit" (sister worked example).

| Assumption                                                                                                  | Where Relied Upon                                                                           | Blast Radius if False                                                                  | Mitigation / Status                                                                                                                                                                              |
| ----------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Operator has a working phone with WhatsApp installed and active network                                     | `qr-link` requires the operator to scan; `pair-link` requires the operator to type the code | Total: cannot pair; CLI times out at `Event::Connected` wait                           | Operator documentation; CLI prints actionable error on `LoggedOut`                                                                                                                               |
| Operator can see the terminal (no headless / no SSH without TTY)                                            | QR is rendered as unicode half-block in terminal                                            | Pairing requires visual access; headless deployments need a different mechanism        | Future Work F1: `octo-whatsapp-onboard serve-qr` over HTTP for headless; not in this RFC                                                                                                         |
| WhatsApp server is reachable from the gateway host (firewall, no regional block)                            | WS connection to `wss://web.whatsapp.com/ws` (or `--ws-url` override)                       | Total: cannot pair or operate                                                          | TLS via whatsapp-rust; no override in production; `R5-M2` hardens WS path; **ACCEPTED RISK** for regional blocks (operator must use a relay)                                                     |
| Stoolap session DB can be created at the configured path with mode 0700/0600                                | `qr-link` / `pair-link` / `whoami` all require the path                                     | Total: CLI exits with `CoreError::Adapter` or permission error                         | CLI creates dir with mode 0700 before adapter starts                                                                                                                                             |
| The phone number entered via `--phone` is the SAME as the phone that will scan the QR or type the pair code | `pair-link` issues a 6-char code bound to that phone                                        | High: pair code expires; operator confused; possible wrong-account link                | CLI pre-validates E.164; documents the binding; pair code is short-lived (60s) and phone-bound by WhatsApp                                                                                       |
| WhatsApp does not change its protocol incompatibly (Signal noise, protobuf, event stream)                   | whatsapp-rust implements the current protocol                                               | Total: adapter cannot connect; `Event::StreamError` pattern                            | whatsapp-rust is pinned and updated by its maintainers; **ACCEPTED RISK** for protocol drift                                                                                                     |
| The stoolap session DB persists across adapter restarts (Signal state is durable)                           | `whoami` reuses the DB; `start_bot` reloads the Signal session                              | High: each restart requires re-pairing                                                 | whatsapp-rust is responsible for durability; `R6-H2` `wait_for_health` is the verification                                                                                                       |
| The bot phone number is not SIM-swapped, stolen, or factory-reset                                           | `Event::Connected` re-resolves the device identity                                          | Critical: identity theft → attacker controls the bot and all joined groups             | Out of protocol scope; **ACCEPTED RISK**; operator's responsibility to secure the SIM and the WhatsApp account                                                                                   |
| The stoolap database is not corrupted (disk failure, partial write)                                         | `start_bot` opens the DB                                                                    | Total: must re-pair                                                                    | `to_disk_json` uses atomic write (tempfile + rename); stoolap's own durability; **ACCEPTED RISK** for hardware failure                                                                           |
| The CLI is run with a user that has permission to create files in `~/.local/share/octo/whatsapp/`           | `qr-link` writes the sidecar + config                                                       | Total: permission denied, CLI exits non-zero                                           | CLI prints actionable error; documents `$XDG_DATA_HOME` override                                                                                                                                 |
| The session DB path is not a symlink to an unexpected location (symlink attack)                             | `start_bot` opens the path                                                                  | High: write to attacker's location, leak Signal keys                                   | **MISSING** — symlink resolution is not checked. Future Work F2: add `std::fs::metadata` + canonicalize + compare to expected canonical path                                                     |
| The `--ws-url` flag is not abused in production (only intended for tests)                                   | Production default is `wss://web.whatsapp.com/ws`                                           | Critical: attacker who controls DNS or `ws_url` config could MitM the noise handshake  | Documented in CLI help; not enforced by code. **ACCEPTED RISK**; F3: add `cfg!(not(debug_assertions))` guard to refuse `--ws-url` in release builds unless `OCTO_WHATSAPP_ALLOW_WS_URL=1` is set |
| The `groups: Vec<String>` config field is the only source of broadcast domain registration                  | `adapter.rs` linear scan                                                                    | High: unconfigured groups silently drop inbound messages                               | Per RFC-0850p, this is the current design. **ACCEPTED RISK**; RFC-0855p-c (DomainCoordinator, 2026-06-16 draft) will add `register_domain` / `list_domains`                                      |
| Multi-device pairing does not silently log out the adapter                                                  | Adapter runs in a long-lived WS connection                                                  | High: operator's phone activity (e.g., pairing a new tablet) could log out the gateway | whatsapp-rust handles reconnection; **ACCEPTED RISK**; F4: add explicit `Replaced` state to the adapter (currently mapped to `LoggedOut`)                                                        |
| `whoami` re-establishing the WS connection is sufficient verification                                       | `whoami` subcommand re-uses the adapter's start_bot path                                    | Low: false positive if the WS is open but the device identity is wrong                 | Cross-checked with `self_handle()` returning the canonical phone; sidecar `self_phone` is the source of truth                                                                                    |
| `group_jid` is shared out-of-band via invite link or mission descriptor                                     | Adapter only joins groups listed in `groups: Vec<String>`                                   | High: node cannot find the group to join without out-of-band coordination              | Specified in §"Group Discovery (E2E IS-1.1 fix)"                                                                                                                                                 |
| DOT envelopes are gossiped within the bound group                                                           | Adapter relays all DOT envelopes received in a joined group                                 | Medium: routing topology must be defined to avoid loops and ensure delivery            | Specified in §"Message Routing Topology (E2E IS-1.4 fix)"                                                                                                                                        |
| Adapter exposes a KickEvent stream for platform-loss detection                                              | DomainCoordinator must react to kicks within the liveness window                            | Critical: without kick detection, the DomainCoordinator cannot transition to Inactive  | Specified in §"Kick Detection (Platform Adapter API) (E2E IS-5.1 fix)"                                                                                                                           |

## Security Considerations

> **E2E fixes (R9-4 fix — structural):** the three subsections below were originally
> added under a duplicate `## Security Considerations (E2E fixes)` heading (which
> was a structural defect in the previous version). They are now merged into
> this `## Security Considerations` section as ordered subsections.

### Group Discovery (E2E IS-1.1 fix)

The `group_jid` (the platform-specific group identifier, e.g., `120363012345678901@g.us` for WhatsApp) is shared out-of-band via one of three channels:

1. **Invite link (Mode C bootstrap, RFC-0851p-a):** the `Invite` envelope embeds the `group_jid` as a typed field. The node parses the invite, extracts the `group_jid`, and uses it to join.
2. **Mission descriptor:** the canonical `(mission_id, domain_id, platform) -> group_jid` mapping is stored in the mission descriptor (RFC-0855p-b §"Data Structures"). The node looks up the mapping when binding.
3. **BIND envelope validation:** the `BindEnvelope` (RFC-0850p-c §2 "Binding Envelope Types") carries the `group_jid` as a typed field. The node MUST validate the `group_jid` against a platform-specific regex before attempting to join:
   - WhatsApp: `^\d+@g\.us$` or `^\d+-[a-z]+@g\.us$`
   - Matrix: `^![A-Za-z0-9]+:[a-z0-9.-]+$`
   - Telegram: `^-100\d+$` (supergroup) or `^-?\d+$` (basic group)

**Order of operations at group join:**

1. Node receives `group_jid` from one of the 3 channels above.
2. Node validates the `group_jid` against the platform regex.
3. Node calls `adapter.join_group(group_jid)`.
4. Adapter returns `JoinResult { joined: bool, retry_after: Option<Duration> }`.
5. If `joined = false` and `retry_after = Some(d)`, the node waits `d` and retries up to 3 times.
6. If all 3 retries fail, the node surfaces a user-facing error and transitions to `UnboundQuarantined`.

### Message Routing Topology (E2E IS-1.4 fix)

DOT envelopes are gossiped (epidemic broadcast) within the bound group. Every node that receives an envelope re-broadcasts it to its peers (other DOT members in the same group) with a small random delay to avoid thundering herd.

- Each envelope carries a `seen_by: BTreeSet<NodeId>` field that tracks which nodes have already seen it. A node drops an envelope whose `seen_by` already contains its own `NodeId`.
- The gossip fanout is `GOSSIP_FANOUT = 3` peers per round (configurable, but 3 is the default).
- The re-broadcast jitter is `GOSSIP_REBROADCAST_JITTER_MS = 500` ms (uniform random in [0, 500]).
- For groups with > 256 members, a Bloom filter (`BLOOM_FILTER_CAPACITY = 1024`, `BLOOM_FILTER_FP_RATE = 0.01`) is used instead of `seen_by` to keep the envelope size bounded.
- RFC-0008 Class B (deterministic per input, but latency-dependent).

### Kick Detection (Platform Adapter API) (E2E IS-5.1 fix)

Each `PlatformAdapter` MUST expose a `KickEvent` stream (or callback) that fires when the bot is removed from a group by an admin or by the platform itself. This is the entry point for the PlatformLoss flow (RFC-0855p-c §"PlatformLoss Envelope").

```rust
/// Event payload for a kick detection.
pub struct KickEvent {
    pub group_id: BroadcastDomainId,
    pub kicked_by: Option<NodeId>,
    pub kicked_at_epoch: u64,
    pub reason: KickReason,
}

pub enum KickReason {
    KickedByAdmin,
    BannedByAdmin,
    LeftVoluntarily,
    GroupDeleted,
    PlatformKick,
}
```

- Detection mechanism: the adapter MUST use the platform's native event stream (e.g., WhatsApp's "removed from group" event from `whatsapp-rust::Event::GroupLeave`). Polling-based detection is NOT permitted.
- Detection latency: ≤ 5 epochs (the HEARTBEAT interval is 30 epochs, so 5 epochs is well within the liveness window). Epoch-by-epoch breakdown: epoch 0 = event occurs on platform, epoch 1 = adapter receives the event, epochs 2-5 = DomainCoordinator processes the event and transitions to Suspect.
- Consumer behavior per `KickReason`:
  - `KickedByAdmin` / `BannedByAdmin` → CoordinatorLifecycle::Active → Suspect → Inactive (slash reason 0x0005: coordinator misbehavior)
  - `LeftVoluntarily` → CoordinatorLifecycle::Active → Handover → Inactive (graceful exit)
  - `GroupDeleted` → CoordinatorLifecycle::Active → Inactive (no slash; the group no longer exists)
  - `PlatformKick` → CoordinatorLifecycle::Active → Inactive (slash reason 0x0005 + operator notification)

### Credential handling

- **`pair_phone`** is accepted via CLI arg or env var (`$OCTO_WHATSAPP_PHONE`). CLI args are visible in `ps` output; env vars are preferred for CI.
- **`session_path`** is the path to a stoolap database containing Signal Protocol keys (noise_key, identity_key, signed_pre_key, prekeys, etc.). The DB file is mode **0600** on Unix.
- **Auto-generated pair codes** are not secrets (60s TTL, operator-visible by design).
- **Custom pair codes** (operator-typed) are redacted in `--verbose` output and never logged.
- **Output file** is mode 0600 on Unix; the WhatsAppConfig is not itself a secret (no tokens are written), but the path is recorded for auditability.
- **stoolap database directory** (parent of `session_path`) is mode 0700 on Unix before the DB is created.

### Log redaction

- All credential fields are redacted in tracing output at every log level.
- `self_phone` is the bot's own number (operator-typed at link time) and is logged with `+E164` formatting (e.g., `+1 555 123 4567`) for auditability. It is not redacted because it is the canonical identifier of the bot.
- whatsapp-rust's internal logs (`tracing::warn!("inbound channel full or closed: {e}")` etc., adapter.rs) are routed through the same redaction layer.
- The `device.pn` field from `wacore::store::Device` is normalized to digits-only (the `@s.whatsapp.net` JID suffix is stripped) before logging.

### Threat model

| Threat                                                    | Impact                          | Mitigation                                                                                                                                                                                                                                                                                                                                                                 |
| --------------------------------------------------------- | ------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Custom pair code in shell history                         | Pair code leak                  | Accept via env var (`$OCTO_WHATSAPP_PAIR_CODE`) or flag; redact in logs (R1-H2)                                                                                                                                                                                                                                                                                            |
| stoolap DB file permissions                               | Signal key leak                 | Mode 0600 on session_path, atomic write via tempfile                                                                                                                                                                                                                                                                                                                       |
| WS URL hijack (DNS poisoning)                             | Man-in-the-middle on first link | TLS via whatsapp-rust (no override; --ws-url is for tests only)                                                                                                                                                                                                                                                                                                            |
| Multiple onboard processes on same session_path           | Stoolap database corruption     | Lockfile advisory (flock) on session_path; adapter's StoolapStore::init_schema is idempotent but concurrent writes can race                                                                                                                                                                                                                                                |
| `Event::LoggedOut` mid-link                               | Half-paired state               | CLI exits 2, sidecar is NOT written (atomic: written only on Event::Connected, which fires after LoggedOut cancels the handshake). R5-M2: if the sidecar write itself fails after Event::Connected (e.g., disk full, permission denied), the link fails with `CoreError::Adapter` — the sidecar is a correctness requirement for fast `session list`, not an optimization. |
| Config JSON field order differs from adapter expectations | Deserialization failure         | Field-by-field serde_json::Map (deterministic order)                                                                                                                                                                                                                                                                                                                       |
| Ctrl-C during config write                                | Partial config file             | Atomic write (tempfile + rename)                                                                                                                                                                                                                                                                                                                                           |

## Adversarial Review

| Threat                                                                                   | Impact                           | Mitigation                                                                                                                     |
| ---------------------------------------------------------------------------------------- | -------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| QR code re-rendered for the wrong session                                                | Operator scans but nothing pairs | QR is event-specific (per Event::PairingQrCode); the CLI passes the entire event through, not just the code                    |
| poll_for_connected misses the brief window between Event::Connected and Event::LoggedOut | CLI exits 2 instead of 0         | Polling interval is 250ms; Event::Connected → device.pn resolution is <100ms in practice. Document the polling assumption.     |
| sidecar JSON for session_meta.json is corrupted                                          | session list fails               | Validate sidecar with serde_json::from_slice; on parse error, fall back to bot startup                                         |
| Self_handle() returns the wrong number (e.g., a different bot's session reused)          | Operator pairs the wrong account | sidecar self_phone is the source of truth for session list; self_handle() is the cross-check                                   |
| `pair-link --phone` accepts a malformed phone and the protocol returns a confusing error | Operator confusion               | CLI pre-validates the phone with regex `^\+[1-9]\d{6,14}$` (E.164) and exits 5 before any network call                         |
| stoolap database does not exist on first link                                            | Init schema failure mid-link     | StoolapStore::new() calls init_schema(); if parent dir is missing, the CLI creates it with mode 0700 before the adapter starts |

## Adversary Analysis

> **The 5-Question Adversary Test:** For every design decision with security implications, enumerate: (1) who benefits from breaking it, (2) what it costs them, (3) what they gain if successful, (4) what's our defense and its cost to legitimate operation, (5) what's the residual risk and is it acceptable. Cross-reference: RFC-0000-template v1.3 §Adversary Analysis; RFC-0855p-b §"Adversary Analysis" (sister worked example).

This section supplements the existing Threat model (§"Security Considerations") and Adversarial Review tables with the 5-Question Test applied to the major architectural decisions in this RFC.

### Decision Table

| Decision                                                                              | Q1 Beneficiary                                                                                 | Q2 Cost to Attacker                                                | Q3 Gain if Successful                                                                  | Q4 Defense (cost to legit op)                                                                                                                | Q5 Residual Risk                                                      |
| ------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ | -------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------- |
| **D-WA-1**: `pair_phone` accepted via CLI arg                                         | Local process observer (any user on the host)                                                  | 0 (just `ps aux`)                                                  | Phone number leak (low sensitivity)                                                    | Env var preferred; documented in help; CLI arg is a fallback                                                                                 | LOW. Phone number is not a secret.                                    |
| **D-WA-2**: Custom `pair_code` accepted via CLI arg                                   | Local process observer                                                                         | 0                                                                  | Pair code leak (60s TTL; usable for 60s to pair the attacker's device)                 | Env var `$OCTO_WHATSAPP_PAIR_CODE` preferred; redaction in `--verbose` output                                                                | LOW. Pair code is short-lived and phone-bound.                        |
| **D-WA-3**: Stoolap DB mode 0600                                                      | Local user on the host                                                                         | 0 (if they can read other users' files, they have bigger problems) | Signal key leak → full identity theft on the platform                                  | Mode 0600 on `session_path`; parent dir mode 0700; atomic write                                                                              | LOW. Standard Unix file permissions.                                  |
| **D-WA-4**: Sidecar JSON written only on `Event::Connected` (atomic)                  | Process killer / disk-full attacker mid-link                                                   | 0 (just kill the process or fill the disk)                         | Half-paired state: `session list` shows the DB but it's not actually paired            | CLI exits 2; sidecar NOT written; atomic write ensures no partial file; **R5-M2** makes sidecar a correctness requirement                    | LOW. Operator must `session remove` and re-pair.                      |
| **D-WA-5**: `--ws-url` flag for test injection                                        | Attacker who controls config                                                                   | 0 (just edit the config)                                           | MitM the noise handshake; impersonate the WhatsApp server; harvest all future messages | TLS via whatsapp-rust; `--ws-url` is a debug-only escape hatch; **NOT** enforced by code                                                     | MEDIUM. **ACCEPTED RISK**; F3 will harden with a release-build guard. |
| **D-WA-6**: `Event::LoggedOut` mid-link → CLI exits 2, no sidecar                     | Attacker who can trigger a LoggedOut (e.g., by pairing a competing device from the same phone) | Must control the bot's phone                                       | Half-paired state, denial of service for the gateway                                   | Sidecar is the correctness check for `session list`; atomic write ensures consistency                                                        | MEDIUM. Recovery is operator-initiated (delete DB, re-pair).          |
| **D-WA-7**: Lockfile (flock) on `session_path` for multi-process safety               | Two concurrent onboard processes on the same DB                                                | 0 (just run two CLIs)                                              | Stoolap DB corruption; partial writes; undefined behavior                              | Advisory lockfile; second process blocks or errors                                                                                           | LOW. Documented; the CLI is intended to be single-process.            |
| **D-WA-8**: `pair-link` pre-validates phone with E.164 regex                          | Attacker who can inject a malformed phone                                                      | 0 (just type it)                                                   | Confusing protocol error from WhatsApp server                                          | Pre-validation: regex `^\+[1-9]\d{6,14}$`, CLI exits 5 before any network call                                                               | LOW. UX improvement, not security.                                    |
| **D-WA-9**: stoolap parent dir created with mode 0700 before adapter starts           | Attacker who can write to a parent dir (e.g., `/tmp` is world-writable)                        | 0                                                                  | Pre-creating a world-readable dir; subsequent DB inherits more permissive umask        | Mode 0700 set explicitly via `std::fs::DirBuilder::new().recursive(true).mode(0o700)`                                                        | LOW.                                                                  |
| **D-WA-10**: `groups: Vec<String>` is a manually-curated allowlist in the config file | Anyone with filesystem write to the config                                                     | 0                                                                  | Add a malicious group → bridge unwanted traffic                                        | Filesystem ACLs; operator trust; **RFC-0855p-c (DomainCoordinator, 2026-06-16 draft)** will add `register_domain` with proper authority      | MEDIUM. **ACCEPTED RISK**; RFC-0855p-c to fix.                        |
| **D-WA-11**: `validate()` is in-memory only (does not hit the network)                | n/a (not a security decision)                                                                  | n/a                                                                | n/a                                                                                    | The CLI does not open WS in `validate()`; the adapter is not constructed                                                                     | n/a. Performance optimization.                                        |
| **D-WA-12**: `whoami` re-establishes WS connection to verify (network-bound, 30s)     | Attacker who can simulate a connected state without actually connecting                        | 0                                                                  | n/a (the bot is already connected; whoami is the verification)                         | The WS re-connect is the only way to verify `device.pn` is reachable; the adapter does not expose a "read device.pn without starting" method | LOW. Performance cost, not security cost.                             |

### Severity Summary

| Severity     | Findings                                                                              |
| ------------ | ------------------------------------------------------------------------------------- |
| **CRITICAL** | None (D-WA-5 mitigated by WhatsApp's TLS; F4 will harden the `--ws-url` escape hatch) |
| **HIGH**     | None                                                                                  |
| **MEDIUM**   | D-WA-5, D-WA-6, D-WA-10 (all three are ACCEPTED RISK with named Future Work)          |
| **LOW**      | D-WA-1, D-WA-2, D-WA-3, D-WA-4, D-WA-7, D-WA-8, D-WA-9, D-WA-12                       |

### Multi-Round Review

This section integrates with BLUEPRINT.md "Adversarial Review Process". The MEDIUM findings (D-WA-5, D-WA-6, D-WA-10) MUST be addressed in the next RFC revision (R15 or R16) via the cited Future Work items. RFC-0855p-c (DomainCoordinator, 2026-06-16 draft) is the highest-priority follow-up because it fixes the most security-relevant gap (D-WA-10: physical group allowlist management).

## Economic Analysis

Not applicable. This is operational tooling with no economic surface.

## Compatibility

### Backward compatibility

- Existing env-var-based deployment continues to work unchanged.
- The onboard tool writes configs that are a strict subset of `WhatsAppConfig`'s schema (existing fields, no new required fields).
- No adapter code changes required for the **runtime** path (the adapter already implements `start_bot` / `self_handle` / `Event::Connected`).

### Forward compatibility

- The `session list/verify/remove` subcommands are designed for multi-account support (future mission).
- The `--session-path` flag allows operators to manage multiple stoolap databases.

### Breaking changes

**Required adapter change:** Add `WhatsAppConfig::validate() -> Result<(), String>`. The current `WhatsAppConfig` (adapter.rs) only has `serde::Deserialize`; the CLI's schema check is **adapter instantiation in unit tests** (load config → `WhatsAppWebAdapter::new(config)` → assert the new() call returns Ok; R1-H3 fixed the drift with the mission's "new test verifies config-from-onboard → adapter instantiation" AC). `validate()` (analogous to `TelegramConfig::validate()` at config.rs) makes the field-shape contract explicit and catches operator errors earlier (e.g., `pair_phone` not in E.164, `ws_url` not `ws://` or `wss://`). This is a **purely additive** change: the adapter's public API gains a new method, but the `serde` representation is unchanged and no existing exhaustive match in the codebase breaks.

**Optional adapter change:** Add a `pub fn has_valid_session(&self) -> bool` to `WhatsAppWebAdapter` that returns `true` if `self_handle().is_some()` AND `bot_handle.is_some()`. The CLI's `whoami` would call this instead of polling `self_handle()`. This is purely additive and out of scope for this mission.

## Test Vectors

### qr-link config output

Input:

```
--session-path /home/user/.local/share/octo/whatsapp/default.session.db \
--groups 120363012345678901@g.us
```

Expected output (structure, paths vary):

```json
{
  "session_path": "/home/user/.local/share/octo/whatsapp/default.session.db",
  "groups": ["120363012345678901@g.us"]
}
```

### pair-link config output

Input:

```
--session-path /home/user/.local/share/octo/whatsapp/default.session.db \
--phone +15551234567
```

Expected output:

```json
{
  "session_path": "/home/user/.local/share/octo/whatsapp/default.session.db",
  "groups": [],
  "pair_phone": "15551234567"
}
```

### Phone validation

| Input             | Expected                            |
| ----------------- | ----------------------------------- |
| `+15551234567`    | Accept (15 digits after +)          |
| `+1555123456`     | Accept (10 digits)                  |
| `15551234567`     | Reject (no `+`) → exit 5            |
| `+0123456789`     | Reject (leading 0 after +) → exit 5 |
| `+1-555-123-4567` | Reject (non-digit) → exit 5         |
| `+`               | Reject (no digits) → exit 5         |

### Error exit codes

| Scenario                             | Expected exit |
| ------------------------------------ | ------------- |
| Invalid `--phone` format             | 5             |
| `Event::LoggedOut` during link       | 2             |
| `Event::LoggedOut` during whoami     | 7             |
| WebSocket connect fail               | 3             |
| `--timeout` elapsed (default 300s)   | 4             |
| Ctrl-C during wait                   | 4             |
| Config file exists, no `--force`     | 5             |
| `session_path` parent dir unwritable | 5             |
| Stoolap schema init failure          | 5             |
| `whoami` finds expired session       | 7             |

### Sidecar JSON

After successful `qr-link`:

```json
{
  "self_phone": "15551234567",
  "linked_at": "2026-06-12T10:30:00Z",
  "mode": "qr-link",
  "groups": ["120363012345678901@g.us"]
}
```

After successful `pair-link`:

```json
{
  "self_phone": "15551234567",
  "linked_at": "2026-06-12T10:30:00Z",
  "mode": "pair-link",
  "groups": []
}
```

## Alternatives Considered

| Approach                                                                            | Pros                                                                        | Cons                                                                                                             |
| ----------------------------------------------------------------------------------- | --------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| **Adapter subcommand** (`octo-cli whatsapp-onboard`)                                | No new crate                                                                | Couples tooling to adapter cdylib; can't run standalone; depends on host process being loaded                    |
| **Reimplement Bot in onboard core**                                                 | No dep on adapter runtime                                                   | Duplicates storage backend, transport factory, device-props; any drift produces sessions the adapter cannot load |
| **Direct `whatsapp-rust` calls from onboard core**                                  | No adapter dep at all                                                       | Same duplication risk as above; cross-crate refactor when the adapter updates                                    |
| **This RFC: standalone binary + core lib (reusing adapter's `WhatsAppWebAdapter`)** | Clean separation, shared runtime, mirrors matrix-onboard + telegram-onboard | One adapter change (`WhatsAppConfig::validate()`); polling-vs-Notify tradeoff                                    |

**Decision:** Standalone binary + core lib, reusing the adapter's `WhatsAppWebAdapter` runtime. Mirrors the proven `octo-matrix-onboard` (0850h-a) and `octo-telegram-onboard` (0850ab-a) patterns. The polling-for-`self_handle()` tradeoff is acceptable because the wait is operator-driven (seconds-to-minutes), not latency-sensitive (sub-second).

## Implementation Phases

### Phase 1: Core + Session Management

- [ ] `octo-whatsapp-onboard-core` library: `qr_link` / `pair_link` modes, session extraction via `Event::Connected`, output writer (with `session_meta.json` sidecar), error types
- [ ] `octo-whatsapp-onboard` binary: `qr-link`, `pair-link`, `whoami`, `session {list, verify, remove}` subcommands
- [ ] Tracing redaction layer (including `pair_code`, `ws_url`, `device.pn`)
- [ ] Adapter change: add `WhatsAppConfig::validate() -> Result<(), String>`
- [ ] Unit tests: phone validation, config round-trip, sidecar JSON shape, redaction layer
- [ ] Integration test: real WhatsApp Web test number (feature-gated, requires `--ws-url` and a test fixture)

## Key Files to Modify

| File                                                 | Change                                                          |
| ---------------------------------------------------- | --------------------------------------------------------------- |
| `crates/octo-adapter-whatsapp/src/adapter.rs`        | Add `WhatsAppConfig::validate()` (additive)                     |
| `crates/octo-whatsapp-onboard/Cargo.toml`            | New crate (binary)                                              |
| `crates/octo-whatsapp-onboard/src/main.rs`           | CLI entry point (clap)                                          |
| `crates/octo-whatsapp-onboard/src/cli.rs`            | Arg structs                                                     |
| `crates/octo-whatsapp-onboard/src/logging.rs`        | Redaction layer                                                 |
| `crates/octo-whatsapp-onboard/src/error.rs`          | Error types + exit codes                                        |
| `crates/octo-whatsapp-onboard/src/output.rs`         | Config writer + sidecar                                         |
| `crates/octo-whatsapp-onboard-core/Cargo.toml`       | New crate (lib)                                                 |
| `crates/octo-whatsapp-onboard-core/src/lib.rs`       | Public API + data structures                                    |
| `crates/octo-whatsapp-onboard-core/src/qr_link.rs`   | QR-link mode                                                    |
| `crates/octo-whatsapp-onboard-core/src/pair_link.rs` | Pair-code mode                                                  |
| `crates/octo-whatsapp-onboard-core/src/session.rs`   | Identity extraction via `Event::Connected`                      |
| `crates/octo-whatsapp-onboard-core/src/output.rs`    | Config writer + sidecar                                         |
| `crates/octo-whatsapp-onboard-core/src/error.rs`     | Error types                                                     |
| (workspace)                                          | Auto-included via `members = ["crates/*"]` in root `Cargo.toml` |

## Future Work

Per the **deferred vs unspecified rule**, every future-work item MUST have a spec — either inline (small items) or a dedicated mission (items needing a design). All F-items below reference their mission in `missions/open/0850p-a-serve-qr-http.md` |
| F2 | Symlink-resolution check on `session_path` before `start_bot` (mitigates D-WA-4 symlink-attack risk) | MEDIUM | Inline: after CLI creates the dir (mode 0700), call `std::fs::metadata(&session_path)` and `std::fs::canonicalize(&session_path)`. If the canonical path's parent != the requested parent, refuse with `CoreError::SessionPathSymlink`. Test: `tempdir/symlink_to_evil` is rejected. | `missions/open/0850p-a-symlink-check.md` |
| F3 | Release-build guard: refuse `--ws-url` in release unless `OCTO_WHATSAPP_ALLOW_WS_URL=1` (mitigates D-WA-5) | MEDIUM | Inline: in `cli.rs`, after arg parsing, `if cfg!(not(debug_assertions)) && args.ws_url.is_some() && std::env::var("OCTO_WHATSAPP_ALLOW_WS_URL").ok().as_deref() != Some("1") { return Err(CliError::WsUrlReleaseForbidden); }`. The help text documents the override. | `missions/open/0850p-a-ws-url-release-guard.md` |
| F4 | Explicit `Replaced` state in `BotLifecycle` (currently mapped to `LoggedOut`, per D-WA-7) | LOW | Inline: add `Replaced: BotState` to the state machine; transition `Active → Replaced` on `Event::LoggedOut` where `cause == Replaced` (or whichever field whatsapp-rust exposes). New subcommand `whoami --detect-replacement` returns a distinct exit code. | `missions/open/0850p-a-replaced-state.md` |
| F5 | Multi-account session store (stoolap-backed; replaces the single-DB-per-host model) | MEDIUM | See mission for design: `session {list,use,import,export}` over a stoolap index, with `whoami --store PATH` for multi-account lookup. Phase 2 of original draft is now a tracked F-item. | `missions/open/0850p-a-multi-account.md` |
| F6 | Adapter-side `has_valid_session()` for high-frequency health checks (replaces 250ms polling) | LOW | See mission for design: add `pub fn has_valid_session(&self) -> bool` to `WhatsAppWebAdapter`; `whoami` calls it instead of polling `self_handle()`. Purely additive. | `missions/open/0850p-a-has-valid-session.md` |
| F7 | `Notify`-based `Event::Connected` observation (replaces polling) | LOW | See mission for design: add `tokio::sync::watch` (or `Notify`) to the adapter; `wait_for_connected` awaits the signal. Cross-crate refactor. | `missions/open/0850p-a-notify-event-connected.md` |
| F8 | `session export` to migrate a session DB between hosts (stoolap file is portable) | LOW | See mission for design: `session export <DB> --out FILE` produces a portable bundle (DB + sidecar + config); `session import` registers a host-local DB. | `missions/open/0850p-a-session-export.md` |
| F9 | CI-mode non-interactive `pair-link` via pre-shared session DB | LOW | See mission for design: in CI, mount a pre-paired session DB; `pair-link` skips the wait and uses the existing identity. | `missions/open/0850p-a-ci-mode-pair-link.md` |

**Note on F1 renumbering (R10-0850p-a):** In the original v1.15 entry, F1=DomainCoordinator and F2-F5 were the headless/symlink/--ws-url/Replaced items. Since DomainCoordinator is now specified in RFC-0855p-c (2026-06-16), the F1-F5 numbering from v1.15 is collapsed to F1-F4 in the table above, and the former "Phase 2: Multi-Account" draft section is promoted to F5 (now a tracked, mission-stubbed item). All body cross-references (Implicit Assumptions, Adversary Analysis, IA D-WA-*) updated.

## Rationale

**Why mirror `octo-matrix-onboard` and `octo-telegram-onboard`?** The binary+core split, clap CLI, tracing redaction, atomic config writer, and sidecar pattern are battle-tested from Missions 0850h-a and 0850ab-a. Reusing the same patterns reduces design risk and makes the codebase consistent.

**Why not embed in the adapter?** The adapter is a cdylib loaded by a host process. Embedding auth tooling would require the host process to be running, defeating the purpose of standalone pre-flight validation. The Matrix and Telegram missions faced the same constraint and made the same call.

**Why reuse `WhatsAppWebAdapter::start_bot()` instead of driving the bot directly?** The adapter's `Event::Connected` handler already resolves `device.pn` into `self_phone` and persists the noise-key handshake. Reimplementing this in the onboard core would mean tracking storage backend, transport factory, http client, device-props override, reconnect logic, and the Event → state machine mapping. Any drift from the adapter's choices would produce sessions the adapter cannot load on next start. The CI cost of "session DB created by onboard, but adapter can't load it" is catastrophic and entirely avoidable.

**Why polling for `Event::Connected`?** The adapter exposes `self_handle()` as a `parking_lot::Mutex<Option<String>>` with no signal. A 250ms polling loop is acceptable for an operator-driven wait (typically 2-30s). Adding a `tokio::sync::watch` to the adapter is a cross-crate refactor that belongs in a follow-up mission, not in the auth-onboarding PR.

**Why one extra exit code (`SessionExpired = 7`)?** WhatsApp's `Event::LoggedOut` is ambiguous: it fires for both "link rejected outright" and "session later expired." A single exit code would conflate two operator-recovery paths. The matrix/telegram tables don't have this ambiguity because their error models are explicit (HTTP 401 vs. SDK state `Closed`).

## Related Use Cases

- **[Social Platform Transport Layer](../../docs/use-cases/social-platform-transport-layer.md)** — The primary use case for the WhatsApp adapter. Defines the broader goal of "DOT transport on social platforms" of which WhatsApp is one instance.
- **[Telegram Auth Onboarding](../../docs/use-cases/telegram-auth-onboarding.md)** — Architectural reference. The `octo-telegram-onboard` binary mirrors the `octo-whatsapp-onboard` design; the WhatsApp CLI was created to bring parity to the WhatsApp adapter, which lacked an equivalent onboard tool at the time of this RFC's authoring.

### Pipeline position

```
Use Case (Social Platform Transport Layer)
   │
   ▼
RFC-0850 (Networking): Deterministic Overlay Transport
   │
   ▼
RFC-0850p-a (this RFC): WhatsApp Auth Onboarding
   │
   ▼
Missions: 0850p-a-{serve-qr-http, symlink-check, multi-account, ...}
```

## Appendices

### A. Canonical Envelope Serialization

All `DOT/1/Pairing*` envelopes (events from the WhatsApp Web protocol) are serialized per RFC-0126 DCS:

1. Header: `envelope_type (4 bytes) || envelope_subtype (4 bytes) || version (2 bytes, big-endian)`
2. Body: `peer_id (32 bytes) || timestamp (8 bytes) || payload (variable)`
3. Hash: `BLAKE3-256(header || body)`
4. Signature: `Ed25519.sign(private_key, hash)` — for adapter-signed envelopes (e.g., `PairingAck`)

### B. Session DB Schema

The TDLib session DB is a SQLite database with the following key tables (managed by `tdlib-rs`):

| Table      | Purpose                                |
| ---------- | -------------------------------------- |
| `users`    | Cached user info (id, name, phone)     |
| `chats`    | Cached chat metadata                   |
| `messages` | Cached message history (DOT envelopes) |
| `sessions` | Active TDLib sessions (one per auth)   |
| `auths`    | Auth state (bot-token or user-account) |

The adapter does NOT directly query the TDLib DB; it uses the `tdlib_rs::client::Client` API. The DB schema is documented here for reference only.

### C. `octo-whatsapp-onboard` Sidecar Format

`session_meta.json` (sibling of the TDLib DB) contains:

```json
{
  "schema_version": 1,
  "user_id": "1234567890",
  "username": "alice",
  "mode": "Bot", // or "User"
  "auth_at_epoch": 12345,
  "session_db_path": "/home/alice/.local/share/octo/whatsapp/default/td.db"
}
```

This sidecar enables fast `session list` (no need to spin up a TDLib client for each entry).

### D. References

- RFC-0126 DCS — Canonical envelope serialization
- RFC-0850 §8.2 — Platform Adapter Contract (Telegram, Matrix, etc. follow the same pattern)
- RFC-0851p-a — Network Bootstrap (companion: how the adapter's node joins the libp2p mesh)
- whatsapp-rust — `https://github.com/jhuntperson/whatsapp-rust` (the underlying Rust binding to the WhatsApp Web multidevice protocol)
- TDLib — `https://github.com/tdlib/td` (the C++ Telegram Database Library; not used by WhatsApp but referenced for session DB schema conventions)

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1.0     | 2026-06-12 | Initial draft                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 1.1     | 2026-06-12 | R1 fixes: removed internal Notify vs polling contradiction (R1-C1), removed `pair_code` field from `WhatsAppSession` (R1-C2), clarified `validate()` is in-memory only (R1-H1), added `$OCTO_WHATSAPP_PAIR_CODE` env var (R1-H2), reconciled deserialize vs adapter-instantiation schema check (R1-H3), pinned `WhatsAppSession` derives to `Debug, Clone` only (R1-M1), pinned polling interval to 250ms in mission AC (R1-M2), renamed `custom_pair_code` to `custom_code` (R1-M3), reframed determinism claim (R1-M4), justified "empty groups is OK" (R1-L1), demoted binary size to stretch target (R1-L2)                                                                                                                                  |
| 1.2     | 2026-06-12 | R2 fixes: fixed `to_disk_json` signature `&self` (R2-C1), removed `pair_code: null` from on-disk test vectors (R2-C2), added `OutputArgs` type to mission data structures (R2-H1), made `session remove` interactive with `--yes` flag and non-TTY fallback (R2-H2), clarified `chrono` is transitive (R2-H3), pinned sidecar `linked_at` to RFC 3339 UTC no-subsec (R2-M1), reordered `CoreError` variants alphabetically (R2-M2), fixed `wait_for_connected` to return `CoreError` (R2-M3), documented `--groups` JID form (R2-L1), documented `--groups` parsing edge cases (R2-L2)                                                                                                                                                           |
| 1.3     | 2026-06-12 | R3 fixes: updated RFC CLI surface to show `OutputArgs` flatten (R3-C1), added explicit `From<CoreError> for OnboardError` impl (R3-C2), removed `pn` from `REDACT_KEYS` to avoid over-redacting `self_phone` log (R3-H1), added `core/time.rs` for the format helper (R3-H2), added 100ms grace period for `Connected→LoggedOut` race (R3-M1), added `parse_groups` value parser (R3-M2), made binary `write` layering explicit (R3-M3), reframed custom pair code redaction as defense-in-depth (R3-L1), added integration test for `Event::StreamError` exhaustion (R3-L2)                                                                                                                                                                     |
| 1.4     | 2026-06-12 | R4 fixes: replaced phantom `bot_handle_is_alive()` with existing `health_check()` (R4-C1; R3-M1 regression — method doesn't exist on `WhatsAppWebAdapter`), use `crate::time::` not `core::time::` in call site (R4-H1), added `POST_CONNECT_GRACE_MS` constant definition + unit test (R4-H2), dropped `[R3-C1]` tag from CLI surface for consistency (R4-M1), removed dead `format_rfc3339_secs` reference (R4-M2), added `From<CoreError>` stub to mission data structure block (R4-M3), reframed whoami latency as <10s (network-bound) not <2s (R4-L1), renamed helper to `format_rfc3339_secs(epoch_secs)` matching matrix pattern (R4-L2)                                                                                                 |
| 1.5     | 2026-06-12 | R5 fixes: `qr_link::run` and `pair_link::run` now call `wait_for_connected` (R5-H1), bumped `whoami` and `session verify` `wait_for_connected` timeouts from 10s to 30s for slow networks (R5-H2), clarified `to_disk_json` round-trip is via adapter instantiation (R5-M1), sidecar is **required** (not optimization), written before config JSON (R5-M2), `format_rfc3339_secs` call site conversion shown (R5-L2)                                                                                                                                                                                                                                                                                                                            |
| 1.6     | 2026-06-12 | R6 fixes: `sidecar::write_sidecar` is `crate::sidecar::write_sidecar` (R6-H1), added `wait_for_health` helper for `session list` fallback (R6-H2), qr-link and pair-link AC specify sidecar-first ordering (R6-M1), pair-link and qr-link sequence diagrams show `Bot + on_event` as a composite of the adapter (R6-M2), dedupe of sidecar fast-path sentence (R6-L1)                                                                                                                                                                                                                                                                                                                                                                            |
| 1.7     | 2026-06-12 | R7 fixes: `wait_for_health` RFC pseudocode added (R7-H1), `whoami` `Result<String, CoreError>` → display conversion shown (R7-M1), `SESSION_LIST_HEALTH_TIMEOUT_SECS = 5` constant extracted (R7-M2), CLI subcommand AC cross-references core AC instead of restating (R7-L1)                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 1.8     | 2026-06-12 | R8 fixes: four constants (POLL_INTERVAL_MS, POST_CONNECT_GRACE_MS, SESSION_LIST_HEALTH_TIMEOUT_SECS, WHOAMI_TIMEOUT_SECS) defined in `core/session.rs` constants block (R8-H1), Quality Gates binary size demoted to "tracked but not enforced" matching R1-L2 (R8-M1), `whoami` CLI surface shows 30s hardcoded timeout (R8-L1)                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 1.9     | 2026-06-12 | R9 fixes: whoami AC subsumed duplicated natural-language bullets into the explicit match (R9-M1), session verify has same `Result<String, CoreError>` → display conversion as whoami (R9-L1)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 1.10    | 2026-06-12 | R10 fixes: `SessionInfo::last_linked_at` changed from `Option<chrono::DateTime<Utc>>` to `Option<String>` (R10-L1: sidecar JSON is a String; avoids chrono dep and parse-from-RFC-3339 complexity); R2-H3's "chrono::Utc::now() in sidecar" claim removed (R4-L2 replaced it with `format_rfc3339_secs`)                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 1.11    | 2026-06-12 | R11 fixes: RFC `SessionInfo::last_linked_at` updated to match the mission's R10-L1 fix (R10 fix was incomplete — only updated the mission, not the RFC; drift between the two docs)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 1.12    | 2026-06-12 | R12 fixes: mission's Location section updated to match the RFC's R1-H1 fix (workspace is auto-included via `members = ["crates/*"]` glob; no manual edit required)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 1.13    | 2026-06-12 | R13 fixes: pair-link sequence diagram now includes the `session_path dir created mode 0700` validation step (was on qr-link but missing from pair-link after R6-M2 refactor)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 1.14    | 2026-06-12 | R14 fixes: §Auth Flow pair-link "Custom pair code" Key design decision no longer claims redaction in output JSON (R3-L1 already established the custom code is never logged; this contradicts)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.15    | 2026-06-15 | Worked-example audit using RFC template v1.3 new sections: added §Roles and Authorities (7 named roles + 3 out-of-scope + DomainCoordinator placeholder), §Lifecycle Requirements (BotLifecycle 8-state machine + transition table + liveness + recovery + time bounds), §Implicit Assumptions Audit (15 entries: 6 ACCEPTED RISK with named Future Work, 1 MISSING-symlink-check, 8 mitigated), §Adversary Analysis (12-decision 5-Question Test; 0 CRITICAL, 0 HIGH, 3 MEDIUM, 8 LOW). Future Work extracted: F1=DomainCoordinator (RFC-0855p-b F1), F2=headless serve-qr, F3=symlink check, F4=--ws-url release guard, F5=Replaced state. Related RFCs: cross-reference added to RFC-0855p-b. RFC template version reference updated to v1.3. |
| 1.16    | 2026-06-16 | Deferred vs Unspecified Rule compliance (R10-batch): (1) F1=DomainCoordinator moved to RFC-0855p-c (2026-06-16 draft); v1.15 F2-F5 renumbered to F1-F4. (2) §Future Work table rebuilt: 9 items (F1-F9) all with mission stubs in `missions/open/0850p-a-f{1..9}-*.md`; inline specs for F1-F4 (small), mission-stubs for F5-F9. (3) Phase 2 (Multi-Account) section removed (now F5 in the table; tracked, not abandoned). (4) TBD                                                                                                                                                                                                                                                                                                              | TBD | TBD row for DomainCoordinator filled with RFC-0855p-c values. (5) All body cross-references to "RFC-0855p-b F1 (DomainCoordinator)" updated to "RFC-0855p-c (DomainCoordinator, 2026-06-16 draft)". (6) Implicit Assumptions Audit ( F4→F3, F5→F4) and Adversary Analysis ( F4→F3) renumbered. (7) Related RFCs updated: 0855p-b → 0855p-c as the DomainCoordinator sister RFC. |
| 1.17    | 2026-12-08 | The helper's clock read moves to the canonical `octo_time::wall` clock. The paragraph claimed the helper was hand-rolled from `SystemTime` + `Duration` and that the sidecar call site evaluated `format_rfc3339_secs(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())`. The date arithmetic is still hand-rolled, and still avoids a direct `chrono` dep; the clock read is no longer hand-rolled. The call-site sentence was already stale: `sidecar.rs` writes `linked_at` through `now_as_rfc3339_secs()`, which wraps `format_rfc3339_secs`. The 20-char `YYYY-MM-DDTHH:MM:SSZ` output format is unchanged and still unit-test-pinned.                                                                                              |

## Related RFCs

- RFC-0850 (Networking): Deterministic Overlay Transport
- RFC-0850p (Networking): DOT WhatsApp Adapter (Native WhatsApp Web Protocol)
- RFC-0850h-a (Networking): Matrix Auth Onboarding CLI (architectural reference)
- RFC-0850ab-a (Networking): Telegram Auth Onboarding CLI (architectural reference)
- RFC-0855p-c (Networking): Domain Coordinator Role (sister RFC; provides the `DomainCoordinator` specialization referenced in §"Roles and Authorities" and §"Implicit Assumptions Audit" D-WA-10)

## Related Missions

- Mission 0850p: DOT WhatsApp Adapter (Implemented)
- Mission 0850h-a: Matrix Auth Onboarding (Implemented — architectural reference)
- Mission 0850ab-a: Telegram Auth Onboarding (Claimed — architectural reference)

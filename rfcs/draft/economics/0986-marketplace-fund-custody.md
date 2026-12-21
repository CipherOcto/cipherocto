# RFC-0986 (Economics): Marketplace Fund Custody and Escrow Settlement

## Status

Draft (v0.2.0)

## Authors

- Author: CipherOcto Core Team

## Maintainers

- Maintainer: CipherOcto Core Team

## Summary

This RFC specifies what it means for the AI quota marketplace to hold buyer
funds, and the custody boundary that makes it safe. It does not put custody in
the discovery facade. `Marketplace` remains a listing, order-book and ranking
index; a separate custody orchestrator owns the purchase lifecycle, the buyer's
hold, settlement, refunds, disputes and slashing over the vault and
reservation substrate of RFC-0960.

The specification adds the missing normative surface:

- one custody boundary and one owner for each value-affecting transition;
- a purchase record whose terminal outcome is explicit rather than inferred
  from a collapsed state;
- a dispute lifecycle with an evidence window, a reason class and the
  `Partial` outcome;
- the ledger meaning of hold, release, refund, partial split and slash, with
  the invariants a funds-holding marketplace must preserve;
- the settlement preconditions that must hold before any token moves;
- amount validation, fail-closed authority, deterministic close triggers, and
  the observability and privacy constraints.

This RFC builds on RFC-0900's settlement and dispute model, RFC-0918's task
market, RFC-0959's settlement receipt, RFC-0960's vaults, reservations and
event log, and RFC-0014's settlement substrate.

## Dependencies

**Requires:**

- RFC-0900 — marketplace settlement model, escrow flow, dispute outcomes,
  dispute evidence classes and slashing model.
- RFC-0918 — task-market lifecycle that consumes the same escrow substrate.
- RFC-0959 — settlement receipt, settlement hash, and replay defense.
- RFC-0959-A1 — delivery envelope and `DealSettled` event.
- RFC-0960 — vaults, reservations, `transfer_events`, audit window and the
  event-sourced ledger.
- RFC-0014 — the frozen settlement substrate and reservation state machine.
- RFC-0105 — deterministic quant arithmetic and the scale-0 `Dqa` type.
- RFC-0126 — deterministic serialization for every hashed preimage.
- RFC-0013 — governance substrate proposal and policy types.
- RFC-0968 — reputation registry, including `GovernanceProof` and
  `GOVERNANCE_QUORUM`.

**Optional:**

- RFC-0862 — spend-ledger atomicity pattern; relevant to the provisional
  off-chain ledger before on-chain settlement.

> **Dependency note.** RFC-0960 and RFC-0014 both name the canonical
> `ReservationState` variants. The landed `octo-settlement-core` type does not
> match either text today (§Settlement Preconditions). This RFC does not add a
> third state machine; it requires the existing two to be reconciled before the
> marketplace uses reservation transitions for value.

## Design Goals

| Goal | Target                                                                                | Metric                                                                                                                              |
| ---- | ------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| G1   | The discovery facade never holds or moves value                                       | No method on `Marketplace` constructs a hold or applies a transfer                                                                  |
| G2   | Every value-affecting transition has exactly one owner and an authorization predicate | Every transition refuses an unauthorized actor in a test; a clean run has one owner per transition                                  |
| G3   | A terminal purchase records how it ended                                              | `Completed`, `CompletedAfterDispute`, `Refunded`, `PartiallyRefunded`, `Expired` and `Cancelled` are distinguishable after the fact |
| G4   | Value is conserved across hold, release, refund, partial split and slash              | Projected balance equals the event-log sum minus active holds; a partial split sums to the held amount exactly                      |
| G5   | No value moves while a settlement precondition fails                                  | Every precondition in §Settlement Preconditions has a negative test and a refusal                                                   |
| G6   | A disputed purchase cannot become permanently invisible                               | A frozen purchase without an available authority is observable and alertable, never auto-released                                   |
| G7   | Two implementations holding identical state close a window identically                | Two nodes with different wall clocks reach the same close decision                                                                  |
| G8   | No non-terminal purchase locks buyer funds without a deterministic exit               | `Reserved`, `Executing` and every window have a recorded deterministic deadline; a seller abort expires and releases the hold       |

## Motivation

### What the tree has today

The marketplace does not currently hold funds, and the parties that would need
to move them are not wired together.

| Fact                                                                                                                                                                                                                                              | Where                                                                                        |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| `Marketplace` has five fields: `repo`, `axes`, `book`, `reputation`, `reputation_compat`; no escrow or slashing field                                                                                                                             | `crates/quota-router-core/src/marketplace/mod.rs`                                            |
| `escrow` and `slashing` are marked **Not wired** in the marketplace module inventory                                                                                                                                                              | same file                                                                                    |
| `Escrow` is a pure state machine; its six fields are `id`, `buyer`, `seller`, `arbitrator`, `amount_micro_octo_w`, `state` and no transition moves funds                                                                                          | `crates/quota-router-core/src/marketplace/escrow.rs`                                         |
| `EscrowState` has no `Partial`, no investigation stage, no timestamps, no dispute reason class and no outcome discriminator; `Settled` merges clean success with a rejected dispute                                                               | same file                                                                                    |
| `Escrow::new` leaves the arbitrator empty and `resolve_valid` / `resolve_invalid` then fail forever; `amount_micro_octo_w` is accepted with no scale or sign validation                                                                           | same file                                                                                    |
| `TaskEscrow` wraps the same `Escrow` and adds no funds; `task_market` is referenced outside its directory only by `pub mod task_market;` and its test file                                                                                        | `crates/quota-router-core/src/task_market/`                                                  |
| The live settlement path records cost without moving tokens; the settlement hash does not bind cost; replay rejection is vacuous in the default CLI configuration; the vault/chain check has no non-test caller; the audit trail is never written | `missions/deferred/the-settlement-path-records-but-never-settles.md`                         |
| `transfer_events` has no `event_type` column                                                                                                                                                                                                      | `crates/octo-vault/migrations/v014__create_transfer_events.sql`                              |
| `transfer_events` has no partial unique index on `settlement_ref`                                                                                                                                                                                 | `crates/octo-vault/migrations/v014__create_transfer_events.sql`                              |
| No persistent reservation table or escrow table exists in the landed migrations                                                                                                                                                                   | `crates/octo-vault/migrations/`, `crates/quota-router-storage/migrations/`                   |
| Two `ReservationState` enums exist: `Pending/Active/Redeemed/Released/Expired/Cancelled/Denied/Settling` in `octo-settlement-core` and `Reserved/Executing/Settled/Auditable/Released/Expired/Cancelled/Frozen` in `quota-router-sm-engine`       | `crates/octo-settlement-core/src/reservation.rs`, `crates/quota-router-sm-engine/src/lib.rs` |
| The `octo-network` served router has no dependency on `quota-router-core` or `quota-router-storage`; `quota-router-cli` has the edge but makes no marketplace call                                                                                | `missions/deferred/the-settlement-path-records-but-never-settles.md`                         |

Holding funds turns the discovery index into a custody system. The gaps above
are not cosmetic once value is at stake: an unbound settlement hash lets an
arbitrary amount be recorded, a vacuous replay check lets a release be repeated,
a missing event-type constraint lets the "at most one release" invariant be a
convention, and a collapsed state machine cannot tell an operator whether a
payment completed or a dispute was lost.

### Why a separate custody boundary

RFC-0900's escrow flow describes what must happen to funds. RFC-0960's vaults,
reservations and `transfer_events` describe the substrate. Neither names which
component owns the value-affecting transitions for a marketplace purchase, and
the existing Rust `Escrow` lives inside the marketplace module while the
facade does not use it.

Placing custody inside `Marketplace` would make a ranking index a custodian and
would put ledger writes, clocks and dispute authority behind the same type that
serves `cheapest`. This RFC keeps the facade read-only and gives custody to an
orchestrator whose only job is the purchase lifecycle.

## Roles and Authorities

Every actor that affects correctness or value is named here with a stable
identifier, an authority scope and a lifecycle.

### Role/Authority Coverage Table

| Role                 | Identifier                                                                                                                    | Authority Scope                                                        | Lifecycle                                                                   | Source/Ref                       |
| -------------------- | ----------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------- | --------------------------------------------------------------------------- | -------------------------------- |
| `Marketplace`        | `crates/quota-router-core/src/marketplace/mod.rs` (`Marketplace`)                                                             | none over value; read/discovery only                                   | stateless per listing lookup; keeps listings, book and reputation           | `marketplace/mod.rs`             |
| Custody orchestrator | proposed Layer C component                                                                                                    | write over purchases, holds, settlement invocation and dispute routing | stateful: owns the purchase lifecycle                                       | RFC-0986 §Lifecycle Requirements |
| Buyer                | canonical DID string                                                                                                          | write: initiate, cancel before execution, file dispute                 | participant per purchase                                                    | RFC-0010                         |
| Seller               | canonical DID string                                                                                                          | write: begin execution                                                 | participant per purchase                                                    | RFC-0010                         |
| Arbitrator authority | `AuthorityRef { authority_id, policy_version }`                                                                               | write: resolve a dispute                                               | named at purchase creation; replaceable only by governance                  | RFC-0986 §Authority              |
| Vault substrate      | RFC-0960 `Vault` / `transfer_events`                                                                                          | write over value and the append-only log                               | vault `Active`/`Frozen` per RFC-0960                                        | RFC-0960 §2.1, §2.5              |
| Slashing ledger      | `(chain_id, provider_id)` row                                                                                                 | write over seller stake                                                | per-chain stake and offense rows                                            | RFC-0900 §Slash Ledger Substrate |
| Governance           | `GovernanceProof` (RFC-0968; `GOVERNANCE_QUORUM = 3` active signers at a recorded `snapshot`, bound to `governance_set_hash`) | write: replace an unavailable authority; order a correction            | proof bound to the governance `snapshot`; replacement recorded per purchase | RFC-0968 §28, RFC-0013           |

### Authority Actions

| Action                                                   | Granting role                          | Scope | Expiry                          | Audit trail                                                                           |
| -------------------------------------------------------- | -------------------------------------- | ----- | ------------------------------- | ------------------------------------------------------------------------------------- |
| Create hold (`Initiated → Reserved`)                     | buyer request, orchestrator validates  | write | single purchase                 | Purchase transition event                                                             |
| Begin execution (`Reserved → Executing`)                 | seller                                 | write | single purchase                 | Purchase transition event; records `executing_height` and `execution_deadline_height` |
| Release to seller (`Settled` / `Auditable` → `Released`) | deterministic close                    | write | single purchase                 | `TransferApplied` event with `settlement_ref`                                         |
| Submit dispute (`→ Frozen`)                              | buyer                                  | write | audit window or `Executing`     | Dispute record and transition event                                                   |
| Resolve dispute (`Frozen → Released`)                    | active authority named on the purchase | write | single dispute                  | Resolution with authority id and policy version                                       |
| Slash seller stake                                       | valid resolution                       | write | chain-scoped stake row          | Slash ledger event                                                                    |
| Replace authority                                        | governance (`GovernanceProof`)         | write | one purchase or dispute         | `AuthorityReplacement` event with `GovernanceProof`, old and new `AuthorityRef`       |
| Correct an applied transfer                              | governance (`GovernanceProof`)         | write | correction window after release | `TransferCorrected` event referencing the original and the proof                      |

### Role Transitions

Roles in this RFC are fixed for the lifetime of a purchase: the buyer and
seller are set at creation. The arbitrator authority changes only through an
`AuthorityReplacement` event carrying a valid `GovernanceProof`; after a
replacement, the last `replacement` in `authority_history` is the active
`AuthorityRef` until replaced again. No role self-elevates, and no role
inherits another role's authority. The seller's only purchase authority is
`Reserved → Executing`; release is a deterministic close and is not
seller-initiated.

### Out-of-Scope Roles

Vault key custodians, chain validators and block producers are outside this
RFC's authority model; this RFC depends on the vault and chain substrate they
operate. Their behaviour is a substrate precondition, not a marketplace role.

## Specification

### §System Architecture

```mermaid
flowchart TB
  Buyer[Buyer] -->|initiate / dispute| Orchestrator
  Seller[Seller] -->|begin execution| Orchestrator
  Authority[Arbitrator authority] -->|resolve| Orchestrator
  Marketplace[Marketplace facade<br/>discovery and ranking] -.->|listing reference| Orchestrator
  Orchestrator --> Purchase[Purchase lifecycle]
  Purchase --> Hold[Reservation hold]
  Purchase --> Settlement[Settlement]
  Purchase --> Dispute[Dispute lifecycle]
  Settlement --> Receipt[SettlementReceipt]
  Settlement --> Vault[Vault substrate]
  Hold --> Vault
  Vault --> Events[transfer_events append-only log]
  Vault --> Projection[balance projection cache]
  Dispute --> Slash[Slashing ledger]
  Slash --> Stake[Seller stake]
```

The dependency direction is Layer A/B settlement and vault substrate → Layer C
orchestrator. The discovery facade does not depend on the vault, and the vault
does not depend on discovery.

### §Data Structures

Canonical identifier and record shapes. Field names are canonical; a wire
encoding is not introduced by this RFC (§Compatibility). `height` is a chain
block height for chain-backed settlement, or the recorded ledger sequence for
the off-chain MVE; value-affecting branches compare heights only.

```rust
type PurchaseId = [u8; 32];
type ReceiptId = [u8; 32];        // RFC-0959 settlement receipt id
type ReservationId = [u8; 32];    // RFC-0960 reservation id

pub struct AuthorityRef {
    pub authority_id: String,      // DID of the dispute authority
    pub policy_version: u32,       // authority policy version resolved at purchase creation
}

pub struct AuthorityReplacement {
    pub previous: AuthorityRef,
    pub replacement: AuthorityRef,
    pub governance_set_hash: [u8; 32],
    pub replaced_at_height: u64,
    pub proof: GovernanceProof,    // RFC-0968: exactly GOVERNANCE_QUORUM (3) active signers
}

pub struct Purchase {
    pub purchase_id: PurchaseId,
    pub listing_ref: [u8; 32],     // ask / listing reference
    pub buyer: String,             // buyer DID
    pub seller: String,            // seller DID
    pub authority: AuthorityRef,   // original authority; active authority is the last replacement, if any
    pub authority_history: Vec<AuthorityReplacement>, // append-only
    pub amount_micro_octo_w: Dqa,  // scale = 0, value > 0
    pub reservation_id: ReservationId,
    pub settlement_ref: Option<ReceiptId>,
    pub visibility: Visibility,    // RFC-0960 visibility class; defaults to Private
    pub audit_window_secs: u64,
    pub evidence_window_secs: u64,
    pub purchase_nonce: u64,       // unique per buyer; distinguishes repeated purchases of one listing
    pub created_height: u64,
    pub reserved_height: Option<u64>,
    pub executing_height: Option<u64>,
    pub settled_height: Option<u64>,
    pub disputed_height: Option<u64>,
    pub released_height: Option<u64>,
    pub hold_deadline_height: Option<u64>,
    pub execution_deadline_height: Option<u64>,
    pub audit_close_height: Option<u64>,
    pub correction_close_height: Option<u64>,
    pub state: PurchaseState,
    pub outcome: Option<TerminalOutcome>,
    pub created_at_unix: u64,      // observability only
    pub reserved_at_unix: Option<u64>,
    pub settled_at_unix: Option<u64>,
    pub disputed_at_unix: Option<u64>,
    pub resolved_at_unix: Option<u64>,
}

pub enum PurchaseState {
    Initiated,
    Reserved,
    Executing,
    Settled,
    Auditable,
    Frozen,
    Expired,
    Cancelled,
    Released,
}

pub enum TerminalOutcome {
    Completed,
    CompletedAfterDispute,
    Refunded,
    PartiallyRefunded,
    Expired,
    Cancelled,
}

pub enum DisputeReasonClass {
    Timeout,
    ProviderError,
    LatencyHigh,
    GarbageResponse,
    FailedResponse,
}

pub enum DisputeOutcome {
    Valid,
    Invalid,
    Partial { buyer_refund_micro_octo_w: Dqa, seller_amount_micro_octo_w: Dqa },
}

pub struct Dispute {
    pub dispute_id: [u8; 32],
    pub purchase_id: PurchaseId,
    pub raised_by: String,         // buyer DID
    pub reason_class: DisputeReasonClass,
    pub evidence_hash: [u8; 32],   // commitment, never prompt content
    pub visibility: Visibility,    // RFC-0960 visibility class; defaults to Private
    pub filed_height: u64,
    pub evidence_window_secs: u64,
    pub evidence_close_height: u64,
    pub state: DisputeState,
    pub resolution: Option<Resolution>,
}

pub enum DisputeState {
    Filed,
    Investigating,
    Resolved,
}

pub struct Resolution {
    pub outcome: DisputeOutcome,
    pub authority_id: String,
    pub policy_version: u32,
    pub resolved_height: u64,
    pub resolved_at_unix: u64,
}
```

Rules on the shapes:

- `purchase_id = BLAKE3(domain || encode(tuple))`, where `domain` is the UTF-8
  bytes `cipherocto/marketplace/purchase/v1` (no terminator), `encode` is RFC-0126
  canonical serialization of the ordered tuple `(listing_ref, buyer, seller,
authority.authority_id, authority.policy_version, amount_micro_octo_w,
purchase_nonce)`, and the tuple order is normative.
- `dispute_id = BLAKE3(domain || encode(tuple))`, where `domain` is the UTF-8
  bytes `cipherocto/marketplace/dispute/v1`, the tuple is `(purchase_id,
raised_by, reason_class_tag, evidence_hash)`, and `reason_class_tag` is the
  1-byte discriminant in declaration order: `Timeout = 0`, `ProviderError = 1`,
  `LatencyHigh = 2`, `GarbageResponse = 3`, `FailedResponse = 4`.
- `amount_micro_octo_w`, `buyer_refund_micro_octo_w` and
  `seller_amount_micro_octo_w` MUST be scale-0 `Dqa` values (RFC-0105); a value
  with a non-zero scale is refused.
- `amount_micro_octo_w` MUST be greater than zero and MUST NOT exceed the
  policy cap resolved at purchase creation. The cap is a policy parameter; this
  RFC does not fix a constant.
- `buyer_refund_micro_octo_w` and `seller_amount_micro_octo_w` MUST each be
  scale-0 and strictly positive (`> 0`) and MUST NOT exceed
  `amount_micro_octo_w`. A negative, zero, non-scale-0 or out-of-range component
  is refused with `SplitComponentInvalid`.
- `authority.authority_id` MUST be non-empty at purchase creation and MUST
  resolve to a configured authority. A purchase created without an authority is
  refused. `authority_history` is append-only; the active authority is the last
  entry's `replacement`, or `authority` when the history is empty.
- Every deadline is stored at the transition that starts its window, so a node
  holding the persisted record never recomputes a deadline from a clock. With
  integer `ceil_div(a, b) = (a + b - 1) / b` and a policy `block_interval_secs >
0`:
  - `hold_deadline_height = reserved_height + ceil_div(hold_window_secs, block_interval_secs)`
  - `execution_deadline_height = executing_height + ceil_div(execution_window_secs, block_interval_secs)`
  - `audit_close_height = settled_height + ceil_div(audit_window_secs, block_interval_secs)`
  - `evidence_close_height = filed_height + ceil_div(evidence_window_secs, block_interval_secs)`
  - `correction_close_height = released_height + ceil_div(correction_window_secs, block_interval_secs)`
  - `authority_unavailable_height = evidence_close_height + ceil_div(authority_unavailable_secs, block_interval_secs)`
    (derived from the dispute record; the rights it unlocks are stated in
    §Authority).
- `visibility` defaults to `Private`. A purchase or dispute record's visibility
  MUST be no broader than the narrowest visibility of its `transfer_events`
  rows, and reads expose the buyer and seller DIDs only to those two parties,
  the active authority, and a governance proof holder (§Privacy).
- `evidence_hash` is a commitment to evidence. Prompt content, API keys and
  raw request bodies MUST NOT be stored in `Dispute`.

### §Lifecycle Requirements

`PurchaseState` is a marketplace-level record; it does not replace
`ReservationState`. The canonical reservation machine remains RFC-0960 §2.3 /
RFC-0014. The accepted texts disagree on several points:

- RFC-0014 permits only `Auditable → Frozen`; RFC-0960 §4's coupling text
  writes `Settled → Frozen` and its diagram draws `Frozen → Dispute → Rollback
or Uphold`;
- RFC-0014 draws `Frozen` as terminal (`Frozen --> [*]`), while RFC-0960 §4
  has `Frozen` proceed through `Dispute` to `Rollback` or `Uphold`;
- RFC-0014's transition table omits the zero-window `Settled → Released` that
  RFC-0960 §4 defines;
- RFC-0960 §4 records state transitions as `ReservationUpdated` events in
  `transfer_events`, while the landed `transfer_events` schema has no
  event-type discriminator; and
- RFC-0960 §2.4/§4 says a `Frozen → Dispute → Rollback` does **not** consume
  the settlement receipt, while this RFC requires every terminal resolution,
  including `Valid`, to consume it (I11, §Algorithms).

For marketplace purchases, this RFC **supersedes RFC-0960 §2.4 and §4 on
receipt consumption**: every terminal resolution consumes the settlement
receipt and records `settlement_ref` exactly once in the persistent replay
index, including `Valid` with no `TransferApplied`. Check 5 records that
reconciliation. Otherwise, until check 5 passes, the check is closed: every
operation whose side effect requires a reservation transition — hold creation,
hold release and refund, and reservation `Released` — is refused with
`SettlementPreconditionFailed` before any state change. The purchase record
carries the marketplace state and outcome, no reservation transition is
executed, and the `Side Effects` column below names the intended reservation
effect subject to that reconciliation. Hold creation records no
`TransferApplied` event.

Purchase lifecycle:

```mermaid
stateDiagram-v2
  [*] --> Initiated: buyer selects a listing
  Initiated --> Reserved: hold created
  Initiated --> Cancelled: buyer cancels before hold
  Reserved --> Executing: seller begins work
  Reserved --> Cancelled: buyer cancels before execution
  Reserved --> Expired: hold deadline reached
  Executing --> Expired: execution deadline reached with no dispute
  Executing --> Frozen: buyer files dispute
  Executing --> Settled: receipt verified
  Settled --> Auditable: audit window opens
  Settled --> Released: zero audit window; deterministic close
  Auditable --> Released: deterministic close
  Auditable --> Frozen: dispute filed inside window
  Frozen --> Released: resolution applied
  Released --> [*]
  Cancelled --> [*]
  Expired --> [*]
```

If `audit_window_secs` is zero, `Settled` transitions directly to `Released`
without an `Auditable` phase, per RFC-0960 §4; RFC-0014's table omits this
edge, and §Settlement Preconditions check 5 reconciles it. A dispute is filed
from `Auditable` inside the audit window, or from `Executing` before the
execution deadline; a zero-window settlement has no audit dispute window.

**Mapping to RFC-0900 §State Machines.** The accepted RFC-0900 names map onto
the more explicit marketplace records as follows; the RFC-0986 names are the
normative forms and the RFC-0900 names are their aliases, not a second state
machine.

| RFC-0900 `Purchase Lifecycle` | RFC-0986 `PurchaseState` / `TerminalOutcome`                                   |
| ----------------------------- | ------------------------------------------------------------------------------ |
| `INITIATED`                   | `Initiated`                                                                    |
| `ESCROWED`                    | `Reserved`, `Executing`, `Settled` and `Auditable` (custody subdivides escrow) |
| `COMPLETED`                   | `Released` with `outcome = Completed`                                          |
| `DISPUTED`                    | `Frozen`                                                                       |
| `REFUNDED`                    | `Released` with `outcome = Refunded` (`Valid`)                                 |
| `CONFIRMED`                   | `Released` with `outcome = CompletedAfterDispute` (`Invalid`)                  |
| — (new)                       | `Expired`, `Cancelled`, `PartiallyRefunded`                                    |

| RFC-0900 `Dispute Lifecycle`          | RFC-0986 `DisputeState` / `DisputeOutcome`                                                              |
| ------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `FILED`                               | `Filed`                                                                                                 |
| `INVESTIGATING`                       | `Investigating`                                                                                         |
| `VALID` / `INVALID` / `PARTIAL`       | `Resolved` with `Resolution.outcome` `Valid` / `Invalid` / `Partial`                                    |
| `SLASHED` / `KEEP` / `PARTIAL_REFUND` | Terminal effects of the `Resolved` outcome (`Refunded` / `CompletedAfterDispute` / `PartiallyRefunded`) |

Every transition above carries an authorization predicate. The `Signing
Requirement` column names the authorization predicate; a wire signature format
is not introduced by this RFC (§Compatibility).

| From        | To          | Trigger                                                            | Deterministic? | Side Effects                                                                                                             | Signing Requirement                                     |
| ----------- | ----------- | ------------------------------------------------------------------ | -------------- | ------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------- |
| `Initiated` | `Reserved`  | buyer initiates with validated amount, authority, vaults and chain | Yes            | create active reservation hold and its reservation transition event; no `TransferApplied`                                | buyer request authorized by the orchestrator            |
| `Initiated` | `Cancelled` | buyer cancels before hold                                          | Yes            | set `outcome` to `Cancelled`                                                                                             | buyer identified                                        |
| `Reserved`  | `Executing` | seller begins work                                                 | Yes            | record `executing_height` and `execution_deadline_height`                                                                | seller identified                                       |
| `Reserved`  | `Cancelled` | buyer cancels before execution                                     | Yes            | release hold; set `outcome` to `Cancelled`                                                                               | buyer identified                                        |
| `Reserved`  | `Expired`   | `height >= hold_deadline_height` with no execution begun           | Yes            | release hold; set `outcome` to `Expired` and `resolved_at_unix`                                                          | n/a (deterministic trigger)                             |
| `Executing` | `Expired`   | `height >= execution_deadline_height` with no dispute filed        | Yes            | release hold; set `outcome` to `Expired` and `resolved_at_unix`                                                          | n/a (deterministic trigger)                             |
| `Executing` | `Frozen`    | buyer files a dispute before the execution deadline                | Yes            | record `disputed_height`; dispute `Filed` and evidence window; no transfer applied                                       | buyer identified                                        |
| `Executing` | `Settled`   | receipt verified and hash/chain checks pass                        | Yes            | attach `settlement_ref`; record `settled_height` and `audit_close_height`; receipt recorded                              | orchestrator after verification                         |
| `Settled`   | `Auditable` | audit window opens                                                 | Yes            | window opens at `settled_height`                                                                                         | n/a                                                     |
| `Settled`   | `Released`  | `audit_window_secs` is zero; deterministic close                   | Yes            | apply release transfer; outcome `Completed`; record `released_height` and `correction_close_height`                      | n/a (deterministic trigger)                             |
| `Auditable` | `Released`  | `height >= audit_close_height`; deterministic close                | Yes            | apply release transfer; outcome `Completed`; record `released_height` and `correction_close_height`                      | n/a (deterministic trigger)                             |
| `Auditable` | `Frozen`    | buyer files dispute inside window (`height <= audit_close_height`) | Yes            | record `disputed_height`; dispute `Filed`; no transfer applied                                                           | buyer identified                                        |
| `Frozen`    | `Released`  | active authority resolves after the evidence window                | Yes            | apply outcome effects in one atomic transaction; record `released_height`, `correction_close_height`, `resolved_at_unix` | active authority matched to the purchase `AuthorityRef` |

A caller holding none of the listed roles for a transition is refused with
`UnauthorizedActor`. The `Side Effects` column names the intended reservation
effect; while check 5 is closed no reservation transition executes
(§Settlement Preconditions check 5), and no reservation transition appends a
`TransferApplied` event.

Dispute lifecycle, separate from the purchase state:

```mermaid
stateDiagram-v2
  [*] --> Filed: buyer files from Auditable or Executing
  Filed --> Investigating: evidence window opens at filed_height
  Investigating --> Resolved: authority rules at or after evidence_close_height
```

| From            | To              | Trigger                                                                                                | Deterministic? | Side Effects                                                                                                             | Signing Requirement                                     |
| --------------- | --------------- | ------------------------------------------------------------------------------------------------------ | -------------- | ------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------- |
| (new)           | `Filed`         | buyer files from `Auditable` inside the audit window or from `Executing` before the execution deadline | Yes            | record `dispute_id`, `reason_class`, `evidence_hash`, `filed_height`, `evidence_window_secs` and `evidence_close_height` | buyer identified                                        |
| `Filed`         | `Investigating` | evidence window opens at `filed_height`                                                                | Yes            | start the evidence clock                                                                                                 | n/a                                                     |
| `Investigating` | `Resolved`      | `height >= evidence_close_height`; authority rules                                                     | Yes            | record `Resolution` with `resolved_height`                                                                               | active authority matched to the purchase `AuthorityRef` |

#### Liveness, Recovery and Time Bounds

- **Liveness check:** no heartbeat. Liveness is the recorded deterministic
  deadline for `Reserved` and `Executing` and the deterministic close of the
  audit, evidence and correction windows; an aged hold or a `Frozen` purchase
  is an alert, not an automatic release.
- **Recovery semantics:** on restart the orchestrator reconstructs state from
  persisted `Purchase`, `Dispute`, reservation and `transfer_events` records. A
  `Frozen` purchase with no reachable authority stays `Frozen` and observable;
  it is never auto-released.
- **Time bounds:** the hold deadline is recorded at hold creation, the
  execution deadline when execution begins, the audit close when settlement is
  recorded, the evidence close when the dispute is filed, and the correction
  close when a release is applied. All are heights per §Data Structures and
  close on the deterministic trigger in §Determinism Requirements.

A resolution MUST NOT be applied while the dispute is `Filed`. It takes effect
only from `Investigating` after the evidence window has closed on the
deterministic trigger in §Determinism Requirements; there is no authority
override of the close trigger. A resolution attempted while the dispute is
`Filed` or while `height < evidence_close_height` is refused with
`WindowNotClosed`. This makes the investigation stage a real timed state
instead of conflating it with `Filed`.

Outcome effects on `Frozen → Released`:

| Outcome   | Buyer hold                                     | Seller                                                         | Seller stake                                   | `TerminalOutcome`       |
| --------- | ---------------------------------------------- | -------------------------------------------------------------- | ---------------------------------------------- | ----------------------- |
| `Valid`   | released back to buyer (refund)                | nothing                                                        | slash applied to the chain-scoped stake ledger | `Refunded`              |
| `Invalid` | applied as one `TransferApplied` to the seller | receives `amount_micro_octo_w`                                 | none                                           | `CompletedAfterDispute` |
| `Partial` | remainder released back to buyer               | receives `seller_amount_micro_octo_w` as one `TransferApplied` | none                                           | `PartiallyRefunded`     |

`Partial` requires `buyer_refund_micro_octo_w` plus
`seller_amount_micro_octo_w` to equal `amount_micro_octo_w` exactly; a split
that does not sum to the held amount is refused. Both components are strictly
positive (§Data Structures), so a full refund or a zero-value `TransferApplied`
is not a valid `Partial`; a full refund is `Valid` with its slash.

**Atomicity.** Every terminal resolution is one transaction. Before any write,
the orchestrator validates the outcome, the scale-0 and strictly positive split
components, conservation, the active-authority match, §Settlement Preconditions
(check 5 included), and, for `Valid`, that the seller's chain-scoped stake row
exists. If any validation fails, no hold release, refund, transfer, slash,
receipt consumption, replay-index entry, outcome change or audit row is written;
the purchase remains `Frozen` and the typed error is returned. On success the
hold release or refund, `TransferApplied` (when applicable), slash (for `Valid`),
receipt consumption, replay-index entry, outcome and resolved fields commit
together. A refused resolution therefore leaves the receipt unconsumed and the
purchase `Frozen`, never half-applied.

Every terminal resolution consumes the settlement receipt and records
`settlement_ref` exactly once in the persistent replay index, whether or not it
appends a `TransferApplied` event. A `Valid` resolution therefore consumes the
receipt even though it appends no transfer.

After `Released`, the outcome is immutable. A correction for an error uses the
RFC-0960 `TransferCorrected` event, is authorized only inside the correction
window by a valid `GovernanceProof`, and never rewrites the outcome.

### §Algorithms

#### Hold creation

1. Validate the purchase: buyer and seller DIDs parse (otherwise
   `PartyInvalid`), amount is scale-0, positive and within the policy cap
   (`AmountInvalid`), authority is present and resolvable (`AuthorityMissing`),
   the buyer vault, seller vault and chain exist (`VaultOrChainInvalid`), the
   seller has a chain-scoped stake row that is not permanently banned
   (`SellerStakeMissing`, `SellerBanned`), and the buyer's available balance per
   RFC-0960 §2.5 is at least `amount_micro_octo_w` (`InsufficientBalance`).
2. Derive `purchase_id` per §Data Structures and refuse a duplicate identifier
   with `DuplicatePurchase`. The same `purchase_id` is never reused after a
   terminal purchase; a new purchase of the listing requires a new
   `purchase_nonce`.
3. Require §Settlement Preconditions checks 1–5 to pass; while check 5 is closed
   (`SettlementPreconditionFailed`) no state is written.
4. In one transaction: create an active reservation against the buyer vault
   for `amount_micro_octo_w` and record its reservation state transition event
   (`ReservationUpdated` in RFC-0960 §4), record `reserved_height` and
   `hold_deadline_height`, and move the purchase to `Reserved` with
   `reserved_at_unix`. The reservation is the hold; hold creation appends no
   `TransferApplied` event and moves no value, and the event's storage is
   governed by §Settlement Preconditions checks 4 and 5.

#### Release

1. Require the purchase state to be `Settled` or `Auditable` for a clean
   release, or `Frozen` with a recorded `Resolution` whose outcome is `Invalid`
   for a post-dispute release. Require a verified receipt and a settlement hash
   that binds cost and the transaction identities, and for a post-dispute
   release that the resolution matches the active `AuthorityRef`.
2. Refuse if the persistent replay index already contains the `settlement_ref`,
   or if the vault row does not exist or its chain does not equal the
   settlement's chain. Require §Settlement Preconditions checks 1–5 to pass.
3. Append exactly one `TransferApplied` event from the buyer vault to the
   seller vault for `amount_micro_octo_w`, with `settlement_ref`.
4. Record `settlement_ref` in the persistent replay index, mark the receipt
   consumed and the reservation `Released`; record `released_height`,
   `correction_close_height` and `resolved_at_unix`; set `outcome` to
   `Completed` for a clean release or `CompletedAfterDispute` after an `Invalid`
   dispute. Steps 3 and 4 commit atomically so a transfer without a recorded
   receipt cannot be replayed.

#### Refund and partial split

Every outcome is one atomic transaction validated per §Lifecycle Requirements
`Atomicity`: validate the outcome, split components (scale-0, strictly
positive, bounded), conservation, active authority, preconditions and — for
`Valid` — the seller's stake row before any write; a refusal writes nothing and
leaves the purchase `Frozen`.

- `Valid`: release the active hold without a `TransferApplied`; record
  `settlement_ref` in the persistent replay index and mark the receipt consumed;
  append the chain-scoped slash event to the seller stake ledger; set `outcome`
  to `Refunded`.
- `Invalid`: apply the release path; set `outcome` to `CompletedAfterDispute`.
- `Partial`: append one `TransferApplied` for
  `seller_amount_micro_octo_w` with `settlement_ref`; record `settlement_ref`
  in the persistent replay index and mark the receipt consumed; release the
  remainder of the hold; set `outcome` to `PartiallyRefunded`.
- `Valid`, `Invalid` and `Partial` each consume the settlement receipt and
  enter `settlement_ref` in the persistent replay index exactly once; receipt
  consumption is not conditional on a `TransferApplied` being appended.
- Neither path writes a second transfer for the refunded part.

#### Authority replacement

1. Require a `Frozen` purchase with an open dispute and `height >=
authority_unavailable_height` (§Data Structures); otherwise the replacement is
   refused with `TransitionNotAllowed` and writes nothing.
2. Verify `proof` as an RFC-0968 `GovernanceProof`: exactly
   `GOVERNANCE_QUORUM = 3` distinct active signers at `snapshot`, the signatures
   valid, and `governance_set_hash ==
GovernanceRegistry::active_set_digest(snapshot)`. An invalid proof is refused
   with `GovernanceProofInvalid` and writes nothing.
3. Require `previous == active AuthorityRef` and that the active authority has
   not already resolved the dispute; a `previous` mismatch is refused
   `AuthorityMismatch` and an already-resolved dispute is refused
   `TransitionNotAllowed`, both writing nothing.
4. Append an `AuthorityReplacement` entry to `authority_history` in one
   transaction with the `AuthorityReplacement` audit event; the last
   `replacement` becomes the active `AuthorityRef` for subsequent resolutions.

#### Correction

1. Require `height >= released_height` and `height <= correction_close_height`
   and a valid `GovernanceProof` as above; a correction outside the window is
   refused with `CorrectionWindowClosed`, an invalid proof with
   `GovernanceProofInvalid`.
2. Append the RFC-0960 `TransferCorrected` event referencing the original
   transfer event; the original stays and the terminal outcome is never
   rewritten.

#### Balance

The canonical balance formula is RFC-0960 §2.5:

```text
Balance = SUM(in) - SUM(out) - SUM(active escrow holds)
```

A hold is created only when `Balance >= amount_micro_octo_w`; a reservation or
transfer that would make the available balance negative is refused. The
projection cache is a cache. Only the event-log projector updates it; no
marketplace or orchestrator path updates the cache directly.

### §Settlement Preconditions

No value moves until all of the following hold. Each is a fail-closed check
with a typed refusal; a failure produces no release, no refund, no slash and no
audit row.

1. **Cost bound to the settlement hash.** The live settlement hash preimage
   includes the settled cost, the capability root hash, the ask id and the
   invocation hash. A record whose hash does not commit to the cost is
   refused.
2. **Persistent replay rejection.** A settlement verdict requires a persistent
   replay index. If the store is unavailable or the CLI is not configured for
   persistence, the operation is refused rather than treated as fresh.
3. **Vault and chain check wired.** The settlement path calls the vault/chain
   verifier; a missing vault or a chain mismatch is refused.
4. **Transfer-event discriminators enforced.** `transfer_events` carries the
   event-type discriminator, and the schema enforces at most one
   `TransferApplied` per `settlement_ref`. Without both, the one-release
   invariant is refused as unenforced.
5. **One reservation state machine and reconciliation with the accepted
   texts.** The landed `octo-settlement-core` enum, RFC-0014's
   `ReservationState` and RFC-0960 §2.3/§4 MUST be reconciled so one canonical
   machine governs reservation transitions, and reservations MUST be persisted
   with their state. The reconciliation MUST resolve at least: whether a
   dispute enters `Frozen` from `Auditable` (RFC-0014) or `Settled` (RFC-0960
   §4 coupling text); whether `Frozen` is terminal (RFC-0014) or proceeds
   through `Dispute` to `Rollback` or `Uphold` (RFC-0960 §4); whether the
   zero-window `Settled → Released` transition exists (RFC-0960 §4) or is
   omitted (RFC-0014's table); how reservation state transitions are recorded,
   since RFC-0960 §4 names `ReservationUpdated` events in `transfer_events`
   while the landed schema has no event-type discriminator; and receipt
   consumption on the dispute branch, where RFC-0960 §2.4/§4 leaves the receipt
   unconsumed on `Frozen → Dispute → Rollback` and this RFC supersedes that
   rule for marketplace purchases (I11). The reconciliation MUST also resolve
   the shared `ReceiptId` carrier: RFC-0959/RFC-0014 text and this RFC use
   `[u8; 32]`, while landed `octo-settlement-core` carries `u64`; the selected
   canonical carrier governs the receipt id in the replay index. The
   purchase-to-reservation mapping MUST be stated as a table. **While check 5
   is closed** — no reconciled canonical machine exists — every operation whose
   side effect requires a reservation transition (hold creation, hold release,
   hold refund and reservation `Released`) is refused with
   `SettlementPreconditionFailed` before any state change, and no reservation
   transition executes. Once the reconciliation lands, that mapping table is
   normative and a purchase or reservation transition the canonical machine
   does not permit is refused with `TransitionNotAllowed`. No reservation
   transition appends a `TransferApplied` event.
6. **Audit trail written after checks.** The settlement audit row is appended
   only after checks 1–5 pass, so the canonical record never records an
   unverified settlement.

The ordering is frozen: 1 binds what the record claims, 2 and 3 make the
verification real, 4 and 5 enforce the ledger invariants, and 6 records the
result.

### §Ledger Invariants

| ID  | Invariant                                                                                                                                                     |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| I1  | Held value exists only as a vault position plus an active reservation. No struct field is custody.                                                            |
| I2  | At most one active hold exists per purchase, and at most one `TransferApplied` exists per `settlement_ref`.                                                   |
| I3  | Every release, refund, partial split and slash is explained by events; the projection equals the log.                                                         |
| I4  | Unknown authority, unknown chain, missing vault, invalid amount or unconfigured replay store refuses; silence never moves funds.                              |
| I5  | History is append-only. Corrections are new `TransferCorrected` events referencing the corrected event; originals stay.                                       |
| I6  | No path other than the event-log projector updates the balance projection cache.                                                                              |
| I7  | Every value-affecting transition is idempotent under its stable key (`purchase_id`, `settlement_ref`, `dispute_id`).                                          |
| I8  | Every value-affecting transition is authorized against the party and role recorded on the purchase.                                                           |
| I9  | Amounts are scale-0, positive and policy-bounded before any hold is created.                                                                                  |
| I10 | A window close is decided by a deterministic trigger, not a node-local wall clock.                                                                            |
| I11 | Every terminal resolution consumes the settlement receipt and records `settlement_ref` once in the replay index, including `Valid` with no `TransferApplied`. |
| I12 | A hold is created only when the buyer's available balance (RFC-0960 §2.5) is at least `amount_micro_octo_w`; available balance never goes negative.           |

### §Authority

- A purchase records an original `AuthorityRef` and an append-only
  `authority_history`. The active `AuthorityRef` is the last entry's
  `replacement`, or `authority` when the history is empty. A resolution MUST
  match the active authority: `resolution.authority_id ==
active.authority_id` and `resolution.policy_version ==
active.policy_version`; a mismatch is refused with `AuthorityMismatch`.
- RFC-0900 §Dispute Evidence Challenge classes map to authority kinds:
  `Timeout`, `ProviderError`, `LatencyHigh` and `FailedResponse` are
  automatic; `GarbageResponse` requires the manual or governance authority.
- Governance is the authority set identified by an RFC-0968 `GovernanceProof`:
  exactly `GOVERNANCE_QUORUM = 3` distinct active signers at a recorded
  `snapshot`, with `governance_set_hash` equal to
  `GovernanceRegistry::active_set_digest(snapshot)`; governance proposal and
  policy types are RFC-0013 `GovernanceProposal` / `GovernancePolicy`.
- The recorded authority is **available** until `authority_unavailable_height`
  and **unavailable** at and after `authority_unavailable_height` when no
  `AuthorityReplacement` has been appended. Before that height, a caller that
  does not match the active `AuthorityRef` is refused `UnauthorizedActor` or
  `AuthorityMismatch`. At or after it, a resolution attempted with no
  replacement appended is refused `AuthorityUnavailable`; the purchase stays
  `Frozen` and no automatic release, refund or slash occurs.
- Once unavailable, an authorized governance event may replace the authority
  for that purchase. The replacement event is `AuthorityReplacement` (embedded
  `GovernanceProof`, `previous`, `replacement`, `governance_set_hash`,
  `replaced_at_height`) and is authorized only at
  `height >= authority_unavailable_height`; its `previous` MUST equal the
  currently active `AuthorityRef`, otherwise it is refused `AuthorityMismatch`.
  An invalid proof is refused with `GovernanceProofInvalid`.
- `Correct an applied transfer` is authorized only by a valid `GovernanceProof`
  inside the correction window `released_height <= height <=
correction_close_height`; outside the window it is refused with
  `CorrectionWindowClosed`.
- A resolution records the deciding authority identity, policy version and
  `resolved_height` with the outcome.

### §Amount and Economic Rules

- A valid dispute refunds the buyer's hold and slashes the seller's stake.
  Those are two separate ledgers and two separate effects; escrowed buyer
  funds are never described as slashed.
- Slash penalties are computed in integer micro-percent (1_000_000 = 100%) over
  the chain-scoped seller stake; floating-point arithmetic is prohibited on the
  value path. The exact integer rule is:
  - `PCT_SCALE = 1_000_000`, `FIRST_OFFENSE_PCT_MICRO = 100_000`,
    `OFFENSE_MULTIPLIER_MICRO = 1_500_000`, `PERMANENT_BAN_AT_MICRO = 500_000`,
    mapping the `0.1`, `1.5` and `0.5` of RFC-0900 §Slashing Model;
  - `pct_micro(0) = FIRST_OFFENSE_PCT_MICRO` and
    `pct_micro(n + 1) = min(PCT_SCALE, floor(pct_micro(n) * OFFENSE_MULTIPLIER_MICRO / PCT_SCALE))`;
  - `penalty_micro_octo_w = min(stake_micro_octo_w, floor(stake_micro_octo_w *
pct_micro(offense_count) / PCT_SCALE))`, computed in `i128` with truncation
    toward zero (floor for non-negative values), capped at the remaining stake;
  - `stake_micro_octo_w' = stake_micro_octo_w - penalty_micro_octo_w` and
    `offense_count' = offense_count + 1`;
  - `cumulative_loss_pct_micro' = floor((initial_stake_micro_octo_w -
stake_micro_octo_w') * PCT_SCALE / initial_stake_micro_octo_w)`, computed in
    `i128`, or `0` when `initial_stake_micro_octo_w` is zero (the slash row
    carries `initial_stake_micro_octo_w` per RFC-0900 §Slash Ledger Substrate);
  - a seller whose `cumulative_loss_pct_micro >= PERMANENT_BAN_AT_MICRO` is
    permanently banned. Hold creation for a permanently banned seller is
    refused with `SellerBanned`, and a `Valid` resolution against an
    already-banned seller applies the buyer refund and consumes the receipt but
    records no further slash.
- Hold creation requires the seller's chain-scoped stake row; absence is
  refused with `SellerStakeMissing`. A `Valid` resolution re-checks the row and
  refuses atomically with `SellerStakeMissing` (the refund is not written and
  the purchase remains `Frozen`).
- A seller with no stake row is refused for slashing rather than treated as a
  zero-stake participant.
- `Partial` components are strictly positive (`> 0`) and must sum to the held
  amount; a zero or non-positive component is refused with
  `SplitComponentInvalid` and a non-conserving split with
  `SplitDoesNotConserve`.
- Dispute bond or fee policy is a protocol parameter, not fixed by this RFC
  (§Open Questions). No false-dispute reputation signal is specified by this
  RFC; that remains an open question rather than a stated defense.

### §Determinism Requirements

| Requirement            | Mechanism                                                                                                                                                                                                                                                                                                                                                |
| ---------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Height source          | `height` is chain block height for chain-backed settlement or the recorded ledger sequence for the off-chain MVE; `block_interval_secs > 0` and `ceil_div(a, b) = (a + b - 1) / b` are policy parameters and integer arithmetic                                                                                                                          |
| Window close           | `audit_close_height = settled_height + ceil_div(audit_window_secs, block_interval_secs)`; recorded at `Settled`; two nodes holding identical records compare only heights                                                                                                                                                                                |
| Expiry                 | `hold_deadline_height = reserved_height + ceil_div(hold_window_secs, block_interval_secs)` and `execution_deadline_height = executing_height + ceil_div(execution_window_secs, block_interval_secs)`; recorded at hold creation and execution begin; `Reserved → Expired` and `Executing → Expired` fire at `height >= deadline` when no dispute is open |
| Evidence window        | `evidence_close_height = filed_height + ceil_div(evidence_window_secs, block_interval_secs)`; recorded at filing; resolution refused below `evidence_close_height`                                                                                                                                                                                       |
| Correction window      | `correction_close_height = released_height + ceil_div(correction_window_secs, block_interval_secs)`; recorded at release; corrections refused above it                                                                                                                                                                                                   |
| Authority availability | `authority_unavailable_height = evidence_close_height + ceil_div(authority_unavailable_secs, block_interval_secs)`; governance replacement refused below it                                                                                                                                                                                              |
| Wall-clock fields      | Observability only; never compared on a value-affecting branch                                                                                                                                                                                                                                                                                           |
| Canonical encoding     | RFC-0126 canonical serialization for every hashed preimage                                                                                                                                                                                                                                                                                               |
| Amount arithmetic      | Scale-0 `Dqa` (RFC-0105) and the integer micro-percent slash formula above; no `f64` on the value path                                                                                                                                                                                                                                                   |

### §RFC-0008 Execution Class Mapping

| Operation                                                       | Class | Rationale                                                         |
| --------------------------------------------------------------- | ----- | ----------------------------------------------------------------- |
| `purchase_id` derivation, settlement hash, receipt id           | A     | Pure functions over canonical bytes                               |
| Hold creation, release, refund, partial split, slash arithmetic | A     | Consensus-relevant value transitions; identical inputs must agree |
| Window close decision                                           | A     | Deterministic height/sequence trigger                             |
| Observability timestamps                                        | B     | Wall clock recorded for telemetry, not a value condition          |

### §Error Handling

Refusals are typed and fail closed:

| Error                          | Trigger                                                                                                                                                                                                                                                                                                                                                     |
| ------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `AmountInvalid`                | `amount_micro_octo_w` has non-zero scale, is non-positive, or is above the policy cap                                                                                                                                                                                                                                                                       |
| `AuthorityMissing`             | Purchase creation without a resolvable authority                                                                                                                                                                                                                                                                                                            |
| `AuthorityMismatch`            | Resolution authority id or policy version differs from the active `AuthorityRef`, or an `AuthorityReplacement.previous` differs from the active `AuthorityRef`                                                                                                                                                                                              |
| `AuthorityUnavailable`         | A resolution is attempted at or after `authority_unavailable_height` while no `AuthorityReplacement` has been appended; the purchase stays `Frozen`                                                                                                                                                                                                         |
| `CorrectionWindowClosed`       | A correction is attempted at `height < released_height` or `height > correction_close_height`                                                                                                                                                                                                                                                               |
| `DuplicateDispute`             | A new dispute is filed for a purchase that already has a dispute; a repeat with the same derived `dispute_id` returns the existing dispute instead                                                                                                                                                                                                          |
| `DuplicatePurchase`            | The derived `purchase_id` already exists, active or terminal                                                                                                                                                                                                                                                                                                |
| `GovernanceProofInvalid`       | A replacement or correction `GovernanceProof` fails RFC-0968 verification                                                                                                                                                                                                                                                                                   |
| `InsufficientBalance`          | Buyer's available balance per RFC-0960 §2.5 is below `amount_micro_octo_w` at hold creation                                                                                                                                                                                                                                                                 |
| `PartyInvalid`                 | Buyer or seller DID fails canonical parse                                                                                                                                                                                                                                                                                                                   |
| `ReplayDetected`               | The persistent replay index already holds the `settlement_ref`                                                                                                                                                                                                                                                                                              |
| `SellerBanned`                 | Hold creation for a seller whose chain-scoped stake row has `cumulative_loss_pct_micro >= PERMANENT_BAN_AT_MICRO`                                                                                                                                                                                                                                           |
| `SellerStakeMissing`           | The seller has no chain-scoped stake row at hold creation, or the row is absent for a required slash                                                                                                                                                                                                                                                        |
| `SettlementPreconditionFailed` | Any check in §Settlement Preconditions fails, including check 5 while the reconciliation is closed                                                                                                                                                                                                                                                          |
| `SplitComponentInvalid`        | A `Partial` split component is negative, zero, non-scale-0, or exceeds the held amount                                                                                                                                                                                                                                                                      |
| `SplitDoesNotConserve`         | A `Partial` split does not sum to the held amount                                                                                                                                                                                                                                                                                                           |
| `TransitionNotAllowed`         | A purchase or dispute transition not listed in §Lifecycle Requirements, an `AuthorityReplacement` attempted on a non-`Frozen` purchase, without an open dispute, before `authority_unavailable_height`, or after the active authority resolved the dispute, or a reservation transition the reconciled canonical machine forbids after check 5 is satisfied |
| `UnauthorizedActor`            | Caller is not the recorded party for the transition                                                                                                                                                                                                                                                                                                         |
| `VaultOrChainInvalid`          | Buyer vault, seller vault or chain does not exist or does not match                                                                                                                                                                                                                                                                                         |
| `WindowNotClosed`              | Resolution attempted while the dispute is `Filed` or while `height < evidence_close_height`                                                                                                                                                                                                                                                                 |

### §Observability and Operations

- Every purchase, hold, settlement, dispute, resolution, authority replacement
  and correction emits a typed event with its height and timestamp; the event
  set is the audit record.
- Operational views: outstanding held value, hold age distribution, purchases
  in `Executing`, purchases in `Frozen`, open disputes, disputed value, and
  slash events.
- Alerts: holds or executions older than the policy window, a `Frozen` purchase
  without a reachable authority, `AuthorityUnavailable` refusals, governance
  replacement or correction attempts refused by proof or window checks,
  projection-vs-log divergence, and a settlement missing its audit trail.
- Recovery reconstructs balances from `transfer_events`; it never edits the
  cache.

### §Privacy

- A dispute records a commitment (`evidence_hash`) and a reason class, never
  prompt content; the automatic-versus-manual verifiability class is derived
  from the reason class per §Authority.
- `Purchase` and `Dispute` each carry an RFC-0960 `Visibility` field (`Public`,
  `Confidential`, `Private`) defaulting to `Private`. A record's visibility MUST
  be no broader than the narrowest visibility of its `transfer_events` rows.
- Access to the buyer and seller DIDs on a purchase or dispute record is
  restricted to the buyer, the seller, the active authority and a
  `GovernanceProof` holder; public or aggregate views redact both DIDs. The
  purchase record therefore links buyer and seller only through the fields the
  transaction requires, and those fields are not broadly readable.
- `Purchase` and `Dispute` state records are retained while non-terminal and
  for a policy `audit_retention_secs` after terminal; archive exposes
  `evidence_hash` and event references only, never evidence content. The
  append-only event history remains subject to §Ledger Invariants I5.
- Telemetry carries event type, timestamp, amount, latency and provider
  identity only as policy allows; no PII.
- API keys remain local and never reach the orchestrator or the marketplace.
- Transfer events honor their visibility class.

## Performance Targets

| Operation      | Target                             | Notes                                                               |
| -------------- | ---------------------------------- | ------------------------------------------------------------------- |
| Hold creation  | One transaction, no transfer event | Reservation write only; preconditions, balance and stake-row checks |
| Release        | One `TransferApplied` event        | Idempotent by `settlement_ref`; atomic with receipt/replay record   |
| State read     | O(1) by purchase id                | Not a scan of the event log                                         |
| Reconciliation | Offline batch                      | Recomputes projection from the log; not on the purchase path        |

## Implicit Assumptions Audit

Categories considered: operator trust (governance set, IA-7), platform trust
(vault/chain substrate, IA-9), time source (wall clock is observability only,
IA-5), network partition (unavailable stores refuse, IA-3/IA-9), upgrade
safety (pre-production clean break; no mixed-version contract in this RFC),
configuration (policy parameters such as `block_interval_secs > 0` and the
amount cap are validated at creation), identity stability (DID parse and
recorded parties; key rotation belongs to RFC-0010/RFC-0968), and resource
availability (buyer balance IA-8, seller stake IA-6, replay store IA-3).

| #     | Assumption                                                                                     | Where Relied Upon                                  | Blast Radius if False                                     | Mitigation / Status                                                                                                                                                                                                                                             |
| ----- | ---------------------------------------------------------------------------------------------- | -------------------------------------------------- | --------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| IA-1  | The vault substrate enforces at most one `TransferApplied` per `settlement_ref`                | §Settlement Preconditions check 4; §Lifecycle      | A retry can release twice                                 | Check 4 refuses until the constraint is landed; tracked to closure by Phase 1; TV-0986-1, TV-0986-2                                                                                                                                                             |
| IA-2  | The settlement hash binds cost and identities                                                  | §Settlement Preconditions check 1; §Lifecycle      | An arbitrary amount is recorded as verified               | Check 1 refuses until fixed; tracked to closure by Phase 1; TV-0986-1                                                                                                                                                                                           |
| IA-3  | A persistent replay index exists                                                               | §Settlement Preconditions check 2; §Algorithms     | A replayed receipt is accepted                            | Check 2 refuses without persistence; tracked to closure by Phase 1; TV-0986-2, TV-0986-11                                                                                                                                                                       |
| IA-4  | One reservation machine exists                                                                 | §Settlement Preconditions check 5; §Lifecycle      | Two implementations disagree on a transition              | Check 5 is closed and refuses until reconciliation; tracked to closure by Phase 1; TV-0986-26                                                                                                                                                                   |
| IA-5  | A block height/sequence is available for every window                                          | §Determinism Requirements                          | Two nodes close differently                               | Off-chain MVE uses its recorded ledger sequence; wall clock is not a fallback; TV-0986-10, TV-0986-13                                                                                                                                                           |
| IA-6  | The seller has a chain-scoped stake row for a slash                                            | §Algorithms hold creation; §Amount                 | Slash silently does nothing                               | Hold creation refused with `SellerStakeMissing`; resolution rechecks atomically; TV-0986-21                                                                                                                                                                     |
| IA-7  | The governance quorum is honest/uncaptured and at least `GOVERNANCE_QUORUM` signers are active | §Authority; §Algorithms authority replacement      | Frozen value or a released transfer is redirected         | RFC-0968 `GovernanceProof` quorum 3 + snapshot binding + height gates + audit elevation; ACCEPTED RISK for quorum compromise owned by RFC-0013/RFC-0968, closure tracked by monitoring every `AuthorityReplacement`/`TransferCorrected`; TV-0986-18, TV-0986-25 |
| IA-8  | The buyer vault enforces available balance sufficiency and never goes negative                 | §Algorithms hold creation; §Balance; I12           | Over-spend or value creation                              | Hold creation refuses with `InsufficientBalance`; release reuses the event-log projection; TV-0986-22                                                                                                                                                           |
| IA-9  | The vault/chain substrate is available and final enough for the recorded height                | §Settlement Preconditions checks 2–3; §Determinism | Release/refund at an unstable height or unavailable store | Checks 2–3 refuse on unavailable replay store or vault/chain mismatch; finality is a substrate precondition; tracked to closure by Phase 1 integration test                                                                                                     |
| IA-10 | Node wall clocks may be skewed without affecting value decisions                               | §Determinism Requirements; §Lifecycle              | Nodes disagree on release or refund                       | Wall-clock fields are observability only; all value branches compare stored heights; TV-0986-10, TV-0986-13                                                                                                                                                     |

## Security Considerations

| Threat                            | Class         | Mitigation                                                                                                                                                                                                                                                                                     |
| --------------------------------- | ------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Consensus attacks                 | Consensus     | No marketplace consensus path of its own; settlement depends on chain finality and the recorded height trigger; cost/identities are bound to the settlement hash and a chain/vault mismatch refuses before any transfer (IA-9)                                                                 |
| Economic exploits                 | Economic      | Scale-0, positive, policy-capped amounts; strict-positive `Partial` components with exact conservation; buyer balance sufficiency (I12); seller stake precondition; audit/reconciliation; open bond policy tracked in Open Question 4                                                          |
| Proof forgery                     | Proof         | Settlement hash binds cost and transaction identities (check 1); receipt verification and persistent replay index; `GovernanceProof` verified against RFC-0968 active-set digest and quorum; evidence is an opaque commitment and manual classes still require a recorded authority resolution |
| Replay attacks                    | Replay        | Persistent replay index, one `TransferApplied` per `settlement_ref`, idempotent transition keys; refuse without the store                                                                                                                                                                      |
| Determinism violations            | Determinism   | Stored height/deadline fields with integer `ceil_div` formulas; wall clocks observability only; RFC-0126 canonical encoding; RFC-0105 `Dqa` and the integer slash formula; TV-0986-10, TV-0986-13, TV-0986-24                                                                                  |
| Double release                    | Integrity     | One hold per purchase, one `TransferApplied` per `settlement_ref`, idempotent retries                                                                                                                                                                                                          |
| Party impersonation               | Authorization | Authorization predicate on every transition against the recorded party; DID parse at creation                                                                                                                                                                                                  |
| Arbitrator capture or abandonment | Authority     | Authority recorded at creation; explicit `GovernanceProof` replacement with height gate; no automatic outcome                                                                                                                                                                                  |
| Governance capture or proof abuse | Authority     | RFC-0968 quorum-3 active-set proof; replacement only after `authority_unavailable_height`; correction only inside `correction_close_height`; every action alerted (IA-7)                                                                                                                       |
| Griefing by dispute / seller DoS  | Economic      | Bounded evidence window and authority review; policy bond/fee is an open parameter; a false-dispute reputation signal is not specified by this RFC (Open Question 7)                                                                                                                           |
| Missing seller stake / evasion    | Admission     | Hold creation refuses a seller without a chain-scoped stake row (`SellerStakeMissing`); resolution rechecks atomically                                                                                                                                                                         |
| Timeout theft                     | Liveness      | Deterministic execution deadline; `Executing → Expired` releases the hold; `Timeout` dispute is filed from `Executing`; refund requires an authorized resolution                                                                                                                               |
| Amount or split abuse             | Amount        | Scale-0, positive, policy-bounded validation at creation; strictly positive conserving split components                                                                                                                                                                                        |
| Chain or vault mismatch           | Integrity     | Fail-closed vault/chain check before any transfer                                                                                                                                                                                                                                              |
| Operator error                    | Correctness   | Append-only `TransferCorrected` inside the correction window with `GovernanceProof`; original event retained; projection rebuilt from log                                                                                                                                                      |

## Adversarial Review

| Failure Mode                                                       | Impact                                                        | Mitigation                                                                                                                               |
| ------------------------------------------------------------------ | ------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| Duplicate release with the same `settlement_ref`                   | Buyer is debited twice or seller paid twice                   | Persistent replay index; `transfer_events` event-type discriminator and partial unique index on `settlement_ref`; `ReplayDetected`       |
| Valid dispute does not consume the receipt                         | The same receipt is released after a full refund              | Every terminal resolution consumes the receipt and records `settlement_ref` in the replay index (I11); supersession recorded in check 5  |
| Refund writes a `TransferApplied`                                  | Buyer is “refunded” while the seller also receives the hold   | `Valid` releases the hold with no `TransferApplied`; separate stake slash; TV-0986-3                                                     |
| Partial split does not conserve or has an invalid component        | Value is created or destroyed                                 | Exact sum (`SplitDoesNotConserve`), strictly positive bounds (`SplitComponentInvalid`); TV-0986-6, TV-0986-7, TV-0986-12                 |
| Unauthorized or mismatched authority resolves                      | Held value is redirected                                      | Active `AuthorityRef` recorded; id and policy version must match; `UnauthorizedActor` / `AuthorityMismatch`                              |
| Resolution before the evidence window closes                       | Authority rules without evidence                              | Resolution refused while `Filed` or below `evidence_close_height` (`WindowNotClosed`); no authority override of close                    |
| Wall-clock-driven close on skewed nodes                            | Nodes disagree on release or refund                           | Stored height/deadline fields with deterministic formulas; wall-clock fields are observability only; TV-0986-10, TV-0986-13              |
| Executing has no exit when a seller aborts                         | Buyer hold locked forever; `Timeout` unreachable              | `Executing → Expired` at `execution_deadline_height`; dispute filing from `Executing`; `Timeout` reachable; TV-0986-16, TV-0986-17       |
| Deterministic trigger inputs absent from records                   | Two nodes cannot compute the same close                       | `settled_height`, deadlines and window closes stored in `Purchase`/`Dispute`; TV-0986-13                                                 |
| Receipt consumption conflicts with RFC-0960                        | Implementations diverge on replay state after a Valid dispute | RFC-0986 supersedes RFC-0960 §2.4/§4 for marketplace purchases; check 5 lists the reconciliation; I11, TV-0986-3, TV-0986-11             |
| Correction authority expires before a wrong release can occur      | A wrong release is not correctable                            | Correction authorized inside `[released_height, correction_close_height]` by `GovernanceProof`; `CorrectionWindowClosed`; TV-0986-25     |
| Non-atomic multi-effect resolution                                 | Half-applied refund/slash or consumed receipt on refusal      | Terminal resolutions validate before writing and commit all effects in one transaction; a refusal leaves `Frozen`; TV-0986-3, TV-0986-21 |
| Missing seller stake row at resolution                             | Slash/refund outcome undefined                                | Hold creation refuses `SellerStakeMissing`; resolution rechecks and refuses atomically; TV-0986-21                                       |
| Buyer balance below the held amount                                | Over-spend or negative balance                                | Hold creation refuses `InsufficientBalance`; I12; TV-0986-22                                                                             |
| Degenerate `Partial` endpoints or non-scale-0 component            | Zero-value transfer or slash-free full refund                 | Components must be scale-0 and strictly positive; `SplitComponentInvalid`; TV-0986-7, TV-0986-12                                         |
| Governance replacement unspecified or unauthenticated              | Frozen value redirected or never recoverable                  | `GovernanceProof` quorum 3, `AuthorityReplacement`, `authority_unavailable_height`; TV-0986-18                                           |
| Authority unavailable has no triggering operation                  | Error variant unreachable                                     | A resolution attempt while unavailable returns `AuthorityUnavailable` and leaves `Frozen`; TV-0986-18                                    |
| Purchase or dispute identifier reuse                               | Idempotency collision or duplicate dispute                    | Exact domain-separated derivations, `purchase_nonce`, `DuplicatePurchase` / `DuplicateDispute`; TV-0986-19, TV-0986-20                   |
| Check 5 gate undecidable while no canonical machine exists         | Hold creation cannot be implemented safely                    | Check 5 is closed and refuses with `SettlementPreconditionFailed` until reconciliation; `TransitionNotAllowed` after it; TV-0986-26      |
| Privacy linkage claim with no record-level rule                    | Buyer-seller DIDs exposed beyond the transaction              | `Visibility` field, access restriction and retention rule; public views redact DIDs; TV-0986-27                                          |
| Purchase transition executes an unpermitted reservation transition | Two reservation machines disagree on state                    | §Settlement Preconditions check 5 closed gate; mapping table after reconciliation; TV-0986-26                                            |

## Adversary Analysis

Each row answers the 5-Question Adversary Test: who benefits, what it costs
them, what they gain, the defense and its cost/false-positive rate, and whether
the residual risk is acceptable and what monitoring detects it.

| ID  | Decision                                             | Q1 Beneficiary                          | Q2 Cost to Attacker                                                                                   | Q3 Gain if Successful                                     | Q4 Defense (cost to legit op; false-positive rate)                                                                                                                                                                                               | Q5 Residual Risk (acceptable? monitoring)                                                                                                                             |
| --- | ---------------------------------------------------- | --------------------------------------- | ----------------------------------------------------------------------------------------------------- | --------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A1  | Buyer may file a dispute that freezes payment        | Malicious buyer                         | DID identity + evidence commitment + dispute bond/fee (open) + reputation signal (not yet specified)  | Avoid payment up to the policy-capped amount              | Evidence window + authority review; cost: one window and one review; false-positive rate not measured, bounded by correction path                                                                                                                | Bond policy unresolved (Open Question 4); acceptable only as a bounded freeze; monitor dispute rate per buyer and reversed outcomes                                   |
| A2  | Seller may begin execution and abort                 | Malicious seller                        | Chain-scoped stake slash (escalating to 50% cap) + DID identity + hold lock during deadline           | Payment without delivery, or lock buyer funds             | `Executing → Expired` at `execution_deadline_height`; buyer dispute from `Executing`; `Valid` refunds and slashes; cost: one deadline window; false-positive rate depends on policy window (slow-but-honest sellers must settle before deadline) | Quality disputes rely on manual authority; acceptable with deadline + dispute + slash; monitor aged `Executing` and expiry rate                                       |
| A3  | Compromised authority resolves a dispute             | Compromised authority key holder        | Key compromise cost in identity layer; resolution must match active `AuthorityRef` and policy version | Redirect held value up to the policy cap                  | Recorded authority + version match; governance replacement requires quorum proof; correction window + audit; cost: one resolution review; false-positive rate low                                                                                | Authority key compromise is out of scope for the marketplace layer; not acceptable alone — requires monitoring of resolutions/corrections and identity-layer rotation |
| A4  | Relayer re-submits a settlement receipt              | Replaying relayer or buyer              | Transaction fee/time; no new credential cost                                                          | Double release of the held amount                         | Persistent replay index + unique `TransferApplied` per `settlement_ref`; cost per submission negligible; false-positive rate zero for unique refs                                                                                                | Requires the relay path to call the same guard; acceptable; monitor `ReplayDetected` and transport warnings                                                           |
| A5  | Governance replaces authority or corrects a transfer | Captured governance quorum (≥3 signers) | Compromise of 3 distinct active signers at a recorded snapshot (no marketplace stake cost)            | Redirect frozen value or alter a released transfer        | RFC-0968 quorum-3 snapshot-bound `GovernanceProof`; replacement only at/after `authority_unavailable_height`; correction only inside correction window; cost: proof verification per action, low; false-positive rate not applicable             | Not acceptable alone on quorum compromise; owned by RFC-0013/RFC-0968; monitor and alert every `AuthorityReplacement`, `TransferCorrected` and refused proof          |
| A6  | Buyer spams disputes to deny seller service          | Malicious buyer                         | Policy dispute bond/fee (open) + DID + bounded evidence window                                        | Freeze seller payment for one evidence window per dispute | Bounded evidence window + authority review; cost: one window and review per dispute; false-positive rate not measured                                                                                                                            | Without a bond the cost is near zero; acceptable only as bounded-duration freeze; monitor dispute frequency per buyer                                                 |
| A7  | Seller without a stake row transacts                 | Stake-evading seller                    | Must hold a seller DID and a listing; no stake locked at entry                                        | Avoid slash collateral                                    | Hold creation refuses `SellerStakeMissing`; resolution rechecks atomically; cost: one lookup; false-positive rate zero for registered sellers                                                                                                    | Acceptable on the marketplace path; registration/listing gate remains with RFC-0900/RFC-0918; monitor `SellerStakeMissing` refusals                                   |
| A8  | Buyer and seller collude to wash-trade               | Colluding buyer/seller pair             | Two DIDs + settlement fees + stake at risk                                                            | Inflate reputation/volume up to the per-purchase cap      | Per-purchase policy cap, audit trail, event-log reconciliation; cost: fees per trade and cap-limited volume; false-positive rate unknown (repeat buyers limited by cap)                                                                          | Reputation farming only partly mitigated; no reputation signal is specified in this RFC — Open Question 7; acceptable only with monitoring and RFC-0968 work          |
| A9  | Forged dispute evidence or settlement proof          | Malicious party                         | Hash preimage or signature forgery; evidence commitment alone does not prove truth for manual class   | False dispute or refund                                   | Settlement hash binds cost/identities; receipt verification; `GovernanceProof` active-set digest; manual authority judges evidence; cost: verification per resolution; false-positive rate depends on manual review                              | Off-chain evidence for `GarbageResponse` is manually judged; acceptable with recorded authority resolution and audit monitoring                                       |
| A10 | Buyer or seller DID key is compromised               | Key thief                               | Compromise of a party DID key (identity-layer cost)                                                   | Redirect payment or lock funds                            | DID authentication on transitions; unique ids/nonces; cost: none extra; false-positive rate not applicable                                                                                                                                       | Identity key compromise is outside this RFC (RFC-0010/RFC-0968); not acceptable alone — requires identity-layer key rotation and audit monitoring                     |

## Economic Analysis

Holding funds creates a float and a lock on buyer capital. The protocol bears:

- capital lockup for the audit window (default 24 hours in RFC-0960 §4 for the
  AI marketplace);
- the cost of a wrong release, which must be correctable rather than silently
  retained, within the bounded post-release correction window;
- the seller's stake, which is the collateral a valid dispute slashes.

A valid dispute has two economic effects, not one: the buyer's held amount is
returned and the seller's stake is reduced. Conflating them would either leave
the buyer unpaid or leave the seller unpenalised. Partial resolution splits
only the held amount and does not slash unless a future policy says so.

### Token Economics Reference

Participants MUST satisfy dual-stake requirements: 1,000 OCTO global stake + role-specific stake per `docs/04-tokenomics/token-design.md`.

## Compatibility

The tree is pre-production; the change is a clean break with no compatibility
alias.

- No wire payload kind is introduced by this RFC. The off-chain MVE carries the
  purchase lifecycle in local storage; a wire transport for purchase, dispute
  or resolution messages is a future amendment and allocates its own payload
  kinds when introduced.
- The existing `marketplace::escrow::Escrow` type is not a funds mechanism and
  is not preserved as one. The orchestrator's purchase record replaces it where
  value is held; the old state machine's gaps are not carried forward.
- `ReservationState` is reduced to one canonical definition; the duplicate
  definition is removed rather than aliased.

## Test Vectors

Property-level test vectors for the implementation:

| ID         | Property                                                    | Expected                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| ---------- | ----------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| TV-0986-1  | Hold then release                                           | Projected balance decreases by the amount; one `TransferApplied` exists                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| TV-0986-2  | Duplicate release with the same `settlement_ref`            | Refused by `ReplayDetected`; still one `TransferApplied`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| TV-0986-3  | Valid dispute                                               | Buyer hold released with no `TransferApplied`; receipt consumed and `settlement_ref` in replay index; slash appended to seller stake ledger; outcome `Refunded`                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| TV-0986-4  | Invalid dispute                                             | One `TransferApplied` to seller; receipt consumed; outcome `CompletedAfterDispute`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| TV-0986-5  | Partial dispute                                             | One transfer of `seller_amount_micro_octo_w`; receipt consumed; remainder released; sum equals held amount; outcome `PartiallyRefunded`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| TV-0986-6  | Partial split sum mismatch                                  | Refused by `SplitDoesNotConserve`; no transfer, hold release or receipt consumption                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| TV-0986-7  | Unauthorized transition caller                              | Refused by `UnauthorizedActor`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| TV-0986-8  | Resolution before the evidence window closes                | Refused by `WindowNotClosed` while the dispute is `Filed` and while `height < evidence_close_height`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| TV-0986-9  | Authority missing at purchase creation                      | Refused by `AuthorityMissing`; no hold created                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| TV-0986-10 | Two nodes with skewed wall clocks at the window boundary    | Same close decision; only stored heights compared                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| TV-0986-11 | Valid dispute, then release with the same `settlement_ref`  | Refused by `ReplayDetected`; no second transfer, refund or slash                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| TV-0986-12 | Partial component negative, zero, non-scale-0 or above held | Refused by `SplitComponentInvalid`; no write occurs                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| TV-0986-13 | Deterministic close formula                                 | `settled_height = 100`, `audit_window_secs = 86400`, `block_interval_secs = 12` gives `audit_close_height = 100 + ceil_div(86400, 12) = 7300`; both nodes read not-closed at height 7299 and closed at height 7300                                                                                                                                                                                                                                                                                                                                                                                                                 |
| TV-0986-14 | Hold expiry and cancellation outcomes                       | `Reserved` at `hold_deadline_height` becomes `Expired` with hold released and outcome `Expired`; `Initiated → Cancelled` sets outcome `Cancelled`; `Reserved → Cancelled` releases hold and sets outcome `Cancelled`                                                                                                                                                                                                                                                                                                                                                                                                               |
| TV-0986-15 | Zero audit window                                           | `audit_window_secs = 0` gives `Settled → Released` at `settled_height`, outcome `Completed`, no `Auditable` phase and no dispute window                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| TV-0986-16 | Execution expiry                                            | `Executing` with no dispute filed at `execution_deadline_height` becomes `Expired`, releases the hold, outcome `Expired`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| TV-0986-17 | `Timeout` dispute from `Executing`                          | Buyer files `Timeout` before `execution_deadline_height`; purchase becomes `Frozen` with dispute `Filed` and `evidence_close_height`; `Valid` refunds and slashes                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| TV-0986-18 | Authority replacement and unavailability                    | At/after `authority_unavailable_height` with no replacement, a resolution is refused `AuthorityUnavailable`, purchase stays `Frozen`, receipt unconsumed; below that height a replacement is refused `TransitionNotAllowed`; invalid proof refused `GovernanceProofInvalid`; `previous` mismatch refused `AuthorityMismatch`; a replacement after the active authority already resolved is refused `TransitionNotAllowed`; valid `GovernanceProof` at/after `authority_unavailable_height` appends `AuthorityReplacement`; subsequent resolution matches the replacement and the original authority is refused `AuthorityMismatch` |
| TV-0986-19 | Duplicate purchase and identifier reuse                     | Same `purchase_id` active or terminal is refused `DuplicatePurchase`; a new `purchase_nonce` derives a distinct `purchase_id`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| TV-0986-20 | Duplicate dispute filing                                    | Repeat filing yielding the same `dispute_id` returns the existing dispute idempotently; a new dispute for a purchase with an existing dispute is refused `DuplicateDispute`                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| TV-0986-21 | Seller stake row missing                                    | Hold creation without a chain-scoped stake row is refused `SellerStakeMissing`; a forced resolution without the row is refused `SellerStakeMissing` atomically: no receipt consumption, transfer, refund or slash, purchase remains `Frozen`                                                                                                                                                                                                                                                                                                                                                                                       |
| TV-0986-22 | Buyer balance below hold amount                             | Hold creation is refused `InsufficientBalance`; no hold created and available balance unchanged (I12)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| TV-0986-23 | Invalid party, vault or chain                               | Unparseable buyer/seller DID refused `PartyInvalid`; missing vault or chain mismatch refused `VaultOrChainInvalid`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| TV-0986-24 | Slash arithmetic rounding                                   | Stake `1_000_001` micro-octo-w, `offense_count = 0` gives `pct_micro = 100_000`, `penalty = floor(1_000_001 * 100_000 / 1_000_000) = 100_000`, remaining `900_001`, `offense_count = 1`, `cumulative_loss_pct_micro = floor(100_000 * 1_000_000 / 1_000_001) = 99_999`; next `pct_micro = 150_000`; truncated toward zero                                                                                                                                                                                                                                                                                                          |
| TV-0986-25 | Correction window                                           | Valid `GovernanceProof` correction at `released_height <= height <= correction_close_height` appends `TransferCorrected` and leaves the outcome unchanged; at `height < released_height` or `height > correction_close_height` refused `CorrectionWindowClosed`; invalid proof refused `GovernanceProofInvalid`                                                                                                                                                                                                                                                                                                                    |
| TV-0986-26 | Check 5 closed gate and post-reconciliation refusal         | While reservation reconciliation is unresolved, hold creation is refused `SettlementPreconditionFailed` with no state change; after reconciliation, an unpermitted reservation/purchase transition is refused `TransitionNotAllowed`                                                                                                                                                                                                                                                                                                                                                                                               |
| TV-0986-27 | Record visibility, redaction and retention                  | `Purchase` and `Dispute` default to `Private`; public/aggregate views redact buyer and seller DIDs; no prompt content is stored; archive exposes `evidence_hash` only                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| TV-0986-28 | Authority mismatch before any replacement                   | Resolution naming a different authority id or policy version than the active `AuthorityRef` is refused `AuthorityMismatch`; no value moves; an `AuthorityReplacement` whose `previous` differs from the active `AuthorityRef` is refused `AuthorityMismatch`                                                                                                                                                                                                                                                                                                                                                                       |
| TV-0986-29 | Slash cumulative loss and permanent ban                     | Initial stake `1_000_000`; offenses 0–2 leave `900_000`, `765_000`, `592_875` with cumulative `100_000`, `235_000`, `407_125`; offense 3 has `pct_micro = 337_500`, `penalty = floor(592_875 * 337_500 / 1_000_000) = 200_095`, remaining `392_780`, `cumulative_loss_pct_micro = 607_220 >= PERMANENT_BAN_AT_MICRO`, so the seller is permanently banned; hold creation is refused `SellerBanned` and a `Valid` resolution applies the buyer refund and records no further slash                                                                                                                                                  |

## Alternatives Considered

- **Option C — separate custody orchestrator (selected).** Keep the discovery
  facade read-only and give the purchase lifecycle, hold, settlement, dispute
  and correction paths to one custody orchestrator. This is the design this RFC
  specifies.
- **Option A — discovery-only end state.** Keep the facade
  `put`/`cheapest`/ranking and never hold funds. This remains a valid decision
  for the RFC owner, but it leaves RFC-0900 §Escrow Flow unimplemented and the
  marketplace unable to settle.
- **Option B — custody inside `Marketplace`.** Directly gives the facade a
  ledger and a clock. Rejected: it puts value-affecting state inside a discovery
  index and breaks dependency direction.
- **Existing `Escrow` state machine as the purchase record.** Rejected: it
  lacks `Partial`, the investigation stage, timestamps, reason class, outcome
  discrimination and amount validation; extending it in place would carry a
  conflated terminal state into a money path.
- **Corrections by updating balances in place.** Rejected by RFC-0960: history
  is append-only and the projection is derived from events.

## Implementation Phases

1. **Phase 0 — decisions.** The RFC owner accepts or rejects funds-in-scope and
   resolves this RFC's Open Questions, including the policy parameters
   (`block_interval_secs`, hold/execution/evidence/correction/availability
   windows, amount cap, bond/fee and retention).
2. **Phase 1 — substrate gates.** Bind cost and identities to the settlement
   hash; wire the vault/chain check; require the persistent replay store;
   repair `transfer_events` discriminators and uniqueness; reconcile the
   reservation machines and the `ReceiptId` carrier, state the purchase-to-
   reservation mapping table, and persist reservations. No value moves in this
   phase.
3. **Phase 2 — holds and release.** Implement the orchestrator, `Purchase`,
   `Dispute`, `AuthorityRef`, identifier derivations, height/deadline fields,
   amount/split validation, balance and stake-row checks, hold, release and
   audit window.
4. **Phase 3 — disputes and slashing.** Add the investigation window, `Partial`
   with strictly positive components, reason classes, evidence commitments,
   `Timeout` filing from `Executing`, `GovernanceProof` authority replacement,
   authority resolution and the integer micro-percent chain-scoped slash.
5. **Phase 4 — operations and corrections.** Telemetry, reconciliation, the
   correction-window `TransferCorrected` workflow with `GovernanceProof`,
   visibility/access/retention rules, and alerts for frozen purchases, aged
   holds and executions.
6. **Phase 5 — facade entry points.** Expose purchase entry points from the CLI
   and served path only after Phases 1–4 hold; update the deferred missions and
   the RFC-owner decision record.

## Key Files to Modify

| File                                                                        | Change                                                                                                                                                                                                                           |
| --------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/quota-router-core/src/marketplace/mod.rs`                           | Keep discovery read-only; no custody surface added                                                                                                                                                                               |
| `crates/quota-router-core/src/marketplace/escrow.rs`                        | Replace or retire the inert escrow as the funds path lands                                                                                                                                                                       |
| `crates/quota-router-core/src/marketplace/slashing.rs`                      | Supply chain-scoped slash effect inputs; replace the landed `f64` penalty/`ProviderStake.cumulative_loss_pct` arithmetic with the integer micro-percent formula in §Amount and Economic Rules (RFC-0900 §Slash Ledger Substrate) |
| `crates/quota-router-core/src/task_market/`                                 | Reuse the purchase record for task-market settlement                                                                                                                                                                             |
| `crates/quota-router-sm-engine/src/`                                        | Reconcile the reservation machine with RFC-0014 and RFC-0960                                                                                                                                                                     |
| `crates/octo-settlement-core/src/reservation.rs`                            | Align the canonical reservation state with RFC-0960 and RFC-0014                                                                                                                                                                 |
| `crates/octo-settlement-core/src/receipt.rs`                                | Reconcile the landed `u64` `ReceiptId` carrier with the `[u8; 32]` text required by check 5                                                                                                                                      |
| `crates/quota-router-storage/src/settlement_verify.rs` and settlement paths | Wire the settlement preconditions into the live path                                                                                                                                                                             |
| `crates/octo-vault/migrations/`                                             | Enforce transfer-event invariants and persist reservations                                                                                                                                                                       |
| `crates/octo-vault/src/`                                                    | Provide vault, reservation and transfer-event primitives                                                                                                                                                                         |
| New custody orchestrator module in the quota-router layer                   | Own the purchase lifecycle, hold, settlement, dispute, authority replacement and correction paths                                                                                                                                |

## Future Work

- A wire transport and payload kinds for purchase, dispute and resolution
  messages.
- On-chain escrow as a contract (RFC-0900 Phase 2).
- Cryptographic proof of response quality for disjoint disputes in place of
  manual authority review.
- Cross-chain slashing coordination, which RFC-0900 leaves to a separate RFC.
- A false-dispute reputation signal and a dispute bond/fee policy, which this
  RFC leaves open.

## Rationale

The design separates discovery from custody. Discovery is cheap and stateless;
custody is not. Keeping the facade read-only preserves the existing marketplace
surface while giving value-affecting transitions one owner, one ledger and one
authorization boundary that can be tested and audited.

The ledger semantics reuse RFC-0960 and RFC-0959 instead of inventing a new
currency or transfer primitive: a hold is a reservation, a release is a single
`TransferApplied` event, a refund is the release of the hold, a partial is a
split transfer plus a released remainder, and a slash is a separate stake-ledger
effect. That keeps the balance formula and the append-only record in one place.

## Version History

| Version | Date       | Status | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| ------- | ---------- | ------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1.0   | 2026-12-21 | Draft  | Initial Draft: custody boundary, purchase and dispute state machines, ledger invariants, settlement preconditions, authority, amount validation, determinism, security, privacy and implementation phases.                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 0.2.0   | 2026-12-21 | Draft  | Round-1 adversarial review fixes: `Executing → Expired` and `Timeout` dispute path; stored height/deadline fields and formulas; RFC-0960 receipt-consumption supersession recorded in check 5; post-release correction window; atomic terminal resolutions; typed errors; exact purchase/dispute id derivations and duplicate semantics; integer slash formula and rounding; RFC-0968 `GovernanceProof` authority replacement and correction; seller stake-row and buyer balance preconditions; 5-question adversary analysis; mandatory security topics; privacy visibility/access/retention rules; expanded test vectors and token economics reference. |

## Related RFCs

- RFC-0900 — AI Quota Marketplace Protocol
- RFC-0918 — Inference Task Market
- RFC-0959 — Ask Settlement Chain (Independent)
- RFC-0959-A1 — Market Delivery Envelope (Amendment)
- RFC-0960 — Grand Design — Vaults, Capabilities, Reservations
- RFC-0014 — Settlement Substrate
- RFC-0862 — Writer Election Bootstrap (spend-ledger atomicity)
- RFC-0126 — Deterministic Serialization
- RFC-0105 — Deterministic Quant Arithmetic (DQA)
- RFC-0013 — Governance Substrate
- RFC-0968 — Reputation Registry

## Related Use Cases

- `docs/use-cases/ai-quota-marketplace.md`

## References

- `docs/architecture/marketplace-funds.md` — research and design analysis
  behind this RFC.
- `docs/architecture/grand-design.md` — navigation reference for RFC-0960.
- `missions/deferred/marketplace-escrow-is-not-wired-into-the-marketplace-facade.md`
  — the deferred wiring mission this RFC unblocks on acceptance.
- `missions/deferred/the-settlement-path-records-but-never-settles.md` —
  settlement-path prerequisites recorded in §Settlement Preconditions.

## Open Questions

1. Does the RFC owner accept that the marketplace holds funds via a separate
   custody orchestrator (Option C), or is discovery-only the intended end
   state?
2. Is the `Partial` outcome required for the first release?
3. Which authority resolves each dispute class in practice, and what is the
   escalation path when the recorded authority is unavailable?
4. What policy cap applies to escrow amounts, and is a dispute bond or fee
   required?
5. Should purchase entry points be exposed from the CLI and served path in
   Phase 5, or remain local until on-chain settlement exists?
6. Is the audit-window default for AI marketplace settlements (24 hours in
   RFC-0960 §4) adopted unchanged, or does the marketplace set its own default?
7. Should a false-dispute reputation signal be added to RFC-0968, and which
   recorder or authority writes it?
8. What values apply to the policy parameters (`block_interval_secs`,
   hold/execution/evidence/correction/authority-unavailability windows, and
   `audit_retention_secs`)?

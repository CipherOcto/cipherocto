# RFC-0986 (Economics): Marketplace Fund Custody and Escrow Settlement

## Status

Draft (v0.1.0)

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

| Role                 | Identifier                                                        | Authority Scope                                                        | Lifecycle                                                         | Source/Ref                       |
| -------------------- | ----------------------------------------------------------------- | ---------------------------------------------------------------------- | ----------------------------------------------------------------- | -------------------------------- |
| `Marketplace`        | `crates/quota-router-core/src/marketplace/mod.rs` (`Marketplace`) | none over value; read/discovery only                                   | stateless per listing lookup; keeps listings, book and reputation | `marketplace/mod.rs`             |
| Custody orchestrator | proposed Layer C component                                        | write over purchases, holds, settlement invocation and dispute routing | stateful: owns the purchase lifecycle                             | RFC-0986 §Lifecycle Requirements |
| Buyer                | canonical DID string                                              | write: initiate, cancel before execution, file dispute                 | participant per purchase                                          | RFC-0010                         |
| Seller               | canonical DID string                                              | write: begin execution, claim release                                  | participant per purchase                                          | RFC-0010                         |
| Arbitrator authority | `AuthorityRef { authority_id, policy_version }`                   | write: resolve a dispute                                               | named at purchase creation; replaceable only by governance        | RFC-0986 §Authority              |
| Vault substrate      | RFC-0960 `Vault` / `transfer_events`                              | write over value and the append-only log                               | vault `Active`/`Frozen` per RFC-0960                              | RFC-0960 §2.1, §2.5              |
| Slashing ledger      | `(chain_id, provider_id)` row                                     | write over seller stake                                                | per-chain stake and offense rows                                  | RFC-0900 §Slash Ledger Substrate |
| Governance           | governance authority set                                          | write: replace an unavailable authority; order a correction            | epoch-bounded authority per the governance RFC                    | RFC-0900 §Dispute Resolution     |

### Authority Actions

| Action                                                   | Granting role                              | Scope | Expiry                  | Audit trail                                        |
| -------------------------------------------------------- | ------------------------------------------ | ----- | ----------------------- | -------------------------------------------------- |
| Create hold (`Initiated → Reserved`)                     | buyer request, orchestrator validates      | write | single purchase         | Purchase transition event                          |
| Begin execution (`Reserved → Executing`)                 | seller                                     | write | single purchase         | Purchase transition event                          |
| Release to seller (`Settled` / `Auditable` → `Released`) | deterministic close                        | write | single purchase         | `TransferApplied` event with `settlement_ref`      |
| Submit dispute (`→ Frozen`)                              | buyer                                      | write | audit window            | Dispute record and transition event                |
| Resolve dispute (`Frozen → Released`)                    | arbitrator authority named on the purchase | write | single dispute          | Resolution with authority id and policy version    |
| Slash seller stake                                       | valid resolution                           | write | chain-scoped stake row  | Slash ledger event                                 |
| Replace authority                                        | governance                                 | write | one purchase or dispute | governance event                                   |
| Correct an applied transfer                              | governance                                 | write | audit window            | `TransferCorrected` event referencing the original |

### Role Transitions

Roles in this RFC are fixed for the lifetime of a purchase: the buyer and
seller are set at creation, and the arbitrator authority changes only through
the explicit governance replacement event. No role self-elevates, and no role
inherits another role's authority.

### Out-of-Scope Roles

Vault key custodians, chain validators and block producers are outside this
RFC's authority model; this RFC depends on the vault and chain substrate they
operate. Their behaviour is a substrate precondition, not a marketplace role.

## Specification

### §System Architecture

```mermaid
flowchart TB
  Buyer[Buyer] -->|initiate / dispute| Orchestrator
  Seller[Seller] -->|begin / claim| Orchestrator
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

The dependency direction is Layer B vault/reservation substrate → Layer C
orchestrator. The discovery facade does not depend on the vault, and the
vault does not depend on discovery.

### §Data Structures

Canonical identifier and record shapes. Field names are canonical; a wire
encoding is not introduced by this RFC (§Compatibility).

```rust
type PurchaseId = [u8; 32];        // BLAKE3 over the canonical purchase inputs
type ReceiptId = [u8; 32];         // RFC-0959 settlement receipt id
type ReservationId = [u8; 32];     // RFC-0960 reservation id

pub struct AuthorityRef {
    pub authority_id: String,      // DID of the dispute authority
    pub policy_version: u32,       // authority policy version resolved at purchase creation
}

pub struct Purchase {
    pub purchase_id: PurchaseId,
    pub listing_ref: [u8; 32],     // ask / listing reference
    pub buyer: String,             // buyer DID
    pub seller: String,            // seller DID
    pub authority: AuthorityRef,
    pub amount_micro_octo_w: Dqa,  // scale = 0, value > 0
    pub reservation_id: ReservationId,
    pub settlement_ref: Option<ReceiptId>,
    pub audit_window_secs: u64,
    pub state: PurchaseState,
    pub outcome: Option<TerminalOutcome>,
    pub created_at_unix: u64,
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
    pub resolved_at_unix: u64,
}
```

Rules on the shapes:

- `amount_micro_octo_w`, `buyer_refund_micro_octo_w` and
  `seller_amount_micro_octo_w` MUST be scale-0 `Dqa` values; a value with a
  non-zero scale is refused.
- `amount_micro_octo_w` MUST be greater than zero and MUST NOT exceed the
  policy cap resolved at purchase creation. The cap is a policy parameter; this
  RFC does not fix a constant.
- `buyer_refund_micro_octo_w` and `seller_amount_micro_octo_w` MUST each be
  non-negative and MUST NOT exceed `amount_micro_octo_w`. A negative or
  out-of-range component is refused with `SplitComponentInvalid`.
- `authority.authority_id` MUST be non-empty at purchase creation and MUST
  resolve to a configured authority. A purchase created without an authority is
  refused.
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
  RFC-0960 §4 defines; and
- RFC-0960 §4 records state transitions as `ReservationUpdated` events in
  `transfer_events`, while the landed `transfer_events` schema has no
  event-type discriminator.

§Settlement Preconditions check 5 requires those points to be reconciled into
one canonical machine before any purchase transition executes as a reservation
transition. Until that check passes, the purchase record carries the
marketplace state and outcome, no reservation transition is executed against a
state the canonical machine forbids, and the `Side Effects` column below names
the intended reservation effect subject to that reconciliation. Hold creation
records the reservation transition event and writes no `TransferApplied`
event.

```mermaid
stateDiagram-v2
  [*] --> Initiated: buyer selects a listing
  Initiated --> Reserved: hold created
  Initiated --> Cancelled: buyer cancels before hold
  Reserved --> Executing: seller begins work
  Reserved --> Cancelled: buyer cancels before execution
  Reserved --> Expired: deadline reached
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
only from `Auditable`; a zero-window settlement has no dispute window.

Every transition above carries an authorization predicate. The `Signing
Requirement` column names the authorization predicate; a wire signature format
is not introduced by this RFC (§Compatibility).

| From        | To          | Trigger                                                            | Deterministic? | Side Effects                                                                              | Signing Requirement                              |
| ----------- | ----------- | ------------------------------------------------------------------ | -------------- | ----------------------------------------------------------------------------------------- | ------------------------------------------------ |
| `Initiated` | `Reserved`  | buyer initiates with validated amount, authority, vaults and chain | Yes            | create active reservation hold and its reservation transition event; no `TransferApplied` | buyer request authorized by the orchestrator     |
| `Initiated` | `Cancelled` | buyer cancels before hold                                          | Yes            | set `outcome` to `Cancelled`                                                              | buyer identified                                 |
| `Reserved`  | `Executing` | seller begins work                                                 | Yes            | none                                                                                      | seller identified                                |
| `Reserved`  | `Cancelled` | buyer cancels before execution                                     | Yes            | release hold; set `outcome` to `Cancelled`                                                | buyer identified                                 |
| `Reserved`  | `Expired`   | deterministic deadline reached                                     | Yes            | release hold; set `outcome` to `Expired`                                                  | n/a (deterministic trigger)                      |
| `Executing` | `Settled`   | receipt verified and hash/chain checks pass                        | Yes            | attach `settlement_ref`; receipt recorded                                                 | orchestrator after verification                  |
| `Settled`   | `Auditable` | audit window opens                                                 | Yes            | window opens                                                                              | n/a                                              |
| `Settled`   | `Released`  | `audit_window_secs` is zero; deterministic close                   | Yes            | apply release transfer; outcome `Completed`                                               | n/a (deterministic trigger)                      |
| `Auditable` | `Released`  | deterministic close                                                | Yes            | apply release transfer; outcome `Completed`                                               | n/a (deterministic trigger)                      |
| `Auditable` | `Frozen`    | buyer files dispute inside window                                  | Yes            | dispute `Filed`; no transfer applied                                                      | buyer identified                                 |
| `Frozen`    | `Released`  | authority resolves after the evidence window                       | Yes            | apply outcome effects                                                                     | authority matched to the purchase `AuthorityRef` |

A caller holding none of the listed roles for a transition is refused with
`UnauthorizedActor`. The `Side Effects` column names the intended reservation
effect; no purchase transition executes a reservation transition that the
reconciled canonical machine does not permit (§Settlement Preconditions
check 5), and no reservation transition appends a `TransferApplied` event.

Dispute lifecycle, separate from the purchase state:

```mermaid
stateDiagram-v2
  [*] --> Filed: buyer files within the window
  Filed --> Investigating: evidence window opens
  Investigating --> Resolved: authority rules
```

| From            | To              | Trigger                                 | Deterministic? | Side Effects                                | Signing Requirement                              |
| --------------- | --------------- | --------------------------------------- | -------------- | ------------------------------------------- | ------------------------------------------------ |
| (new)           | `Filed`         | buyer files within the audit window     | Yes            | record reason class and evidence commitment | buyer identified                                 |
| `Filed`         | `Investigating` | evidence window opens                   | Yes            | start the evidence clock                    | n/a                                              |
| `Investigating` | `Resolved`      | authority rules after the window closes | Yes            | record `Resolution`                         | authority matched to the purchase `AuthorityRef` |

#### Liveness, Recovery and Time Bounds

- **Liveness check:** no heartbeat. Liveness is the recorded deterministic
  deadline for `Reserved` and the deterministic close of the audit or evidence
  window; an aged hold or a `Frozen` purchase is an alert, not an automatic
  release.
- **Recovery semantics:** on restart the orchestrator reconstructs state from
  persisted `Purchase`, reservation and `transfer_events` records. A `Frozen`
  purchase with no reachable authority stays `Frozen` and observable; it is
  never auto-released.
- **Time bounds:** the hold deadline is recorded at creation; the audit and
  evidence windows are bounded by the recorded window length and close on the
  deterministic trigger in §Determinism Requirements.

A resolution MUST NOT be applied while the dispute is `Filed`. It takes effect
only from `Investigating` after the evidence window has closed on the
deterministic trigger in §Determinism Requirements; there is no authority
override of the close trigger. This makes the investigation stage a real timed
state instead of conflating it with `Filed`.

Outcome effects on `Frozen → Released`:

| Outcome   | Buyer hold                                     | Seller                                                         | Seller stake                                   | `TerminalOutcome`       |
| --------- | ---------------------------------------------- | -------------------------------------------------------------- | ---------------------------------------------- | ----------------------- |
| `Valid`   | released back to buyer (refund)                | nothing                                                        | slash applied to the chain-scoped stake ledger | `Refunded`              |
| `Invalid` | applied as one `TransferApplied` to the seller | receives `amount_micro_octo_w`                                 | none                                           | `CompletedAfterDispute` |
| `Partial` | remainder released back to buyer               | receives `seller_amount_micro_octo_w` as one `TransferApplied` | none                                           | `PartiallyRefunded`     |

`Partial` requires `buyer_refund_micro_octo_w` plus
`seller_amount_micro_octo_w` to equal `amount_micro_octo_w` exactly; a split
that does not sum to the held amount is refused.

Every terminal resolution consumes the settlement receipt and records
`settlement_ref` exactly once in the persistent replay index, whether or not it
appends a `TransferApplied` event. A `Valid` resolution therefore consumes the
receipt even though it appends no transfer.

After `Released`, the outcome is immutable. A correction for an error uses the
RFC-0960 `TransferCorrected` event and never rewrites the outcome.

### §Algorithms

#### Hold creation

1. Validate the purchase: buyer and seller DIDs parse, amount is scale-0 and
   positive and within the policy cap, authority is present and resolvable,
   and the buyer vault, seller vault and chain exist.
2. Derive `purchase_id` from canonical inputs; refuse a duplicate active
   purchase with the same identifier.
3. Create an active reservation against the buyer vault for
   `amount_micro_octo_w` and record its reservation state transition event
   (`ReservationUpdated` in RFC-0960 §4). The reservation is the hold; hold
   creation appends no `TransferApplied` event and moves no value, and the
   event's storage is governed by §Settlement Preconditions checks 4 and 5.
4. Move the purchase to `Reserved` and record `reserved_at_unix`.

#### Release

1. Require the purchase state to be `Settled` or `Auditable` for a clean
   release, or `Frozen` with a recorded `Resolution` whose outcome is `Invalid`
   for a post-dispute release. Require a verified receipt and a settlement hash
   that binds cost and the transaction identities.
2. Refuse if the persistent replay index already contains the `settlement_ref`,
   or if the vault row does not exist or its chain does not equal the
   settlement's chain.
3. Append exactly one `TransferApplied` event from the buyer vault to the
   seller vault for `amount_micro_octo_w`, with `settlement_ref`.
4. Record `settlement_ref` in the persistent replay index, mark the receipt
   consumed and the reservation `Released`; set `outcome` to `Completed` for a
   clean release or `CompletedAfterDispute` after an `Invalid` dispute, and
   record `resolved_at_unix`. Steps 3 and 4 commit atomically so a transfer
   without a recorded receipt cannot be replayed.

#### Refund and partial split

- `Valid`: release the active hold without a `TransferApplied`; record
  `settlement_ref` in the persistent replay index and mark the receipt
  consumed; append the chain-scoped slash event to the seller stake ledger;
  set `outcome` to `Refunded`.
- `Invalid`: apply the release path; set `outcome` to `CompletedAfterDispute`.
- `Partial`: append one `TransferApplied` for
  `seller_amount_micro_octo_w` with `settlement_ref`; record `settlement_ref`
  in the persistent replay index and mark the receipt consumed; release the
  remainder of the hold; set `outcome` to `PartiallyRefunded`.
- `Valid`, `Invalid` and `Partial` each consume the settlement receipt and
  enter `settlement_ref` in the persistent replay index exactly once; receipt
  consumption is not conditional on a `TransferApplied` being appended.
- Neither path writes a second transfer for the refunded part.

#### Balance

The canonical balance formula is RFC-0960 §2.5:

```text
Balance = SUM(in) - SUM(out) - SUM(active escrow holds)
```

The projection cache is a cache. Only the event-log projector updates it; no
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
   omitted (RFC-0014's table); and how reservation state transitions are
   recorded, since RFC-0960 §4 names `ReservationUpdated` events in
   `transfer_events` while the landed schema has no event-type discriminator.
   The purchase-to-reservation mapping MUST be stated as a table. Until that
   reconciliation lands, the purchase record stores its own state and outcome,
   an operation whose intended reservation effect the canonical machine does
   not permit is refused with `TransitionNotAllowed`, and no reservation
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

### §Authority

- A purchase records an `AuthorityRef`. A resolution MUST match
  `resolution.authority_id == purchase.authority.authority_id` and
  `resolution.policy_version == purchase.authority.policy_version`; a mismatch
  is refused.
- RFC-0900 §Dispute Evidence Challenge classes map to authority kinds:
  `Timeout`, `ProviderError`, `LatencyHigh` and `FailedResponse` are
  automatic; `GarbageResponse` requires the manual or governance authority.
- If the recorded authority is unavailable, an authorized governance event may
  replace it for that purchase. Until it does, the purchase remains `Frozen`;
  no automatic release, refund or slash occurs.
- A resolution records the deciding authority identity and policy version with
  the outcome.

### §Amount and Economic Rules

- A valid dispute refunds the buyer's hold and slashes the seller's stake.
  Those are two separate ledgers and two separate effects; escrowed buyer
  funds are never described as slashed.
- Slash penalties are computed in integer micro-percent (1_000_000 = 100%) over
  the chain-scoped seller stake; floating-point arithmetic is prohibited on the
  value path.
- A seller with no stake row is refused for slashing rather than treated as a
  zero-stake participant.
- Dispute bond or fee policy is a protocol parameter, not fixed by this RFC
  (§Open Questions).

### §Determinism Requirements

| Requirement        | Mechanism                                                                                                                                                                   |
| ------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Window close       | `close_block_height = settled_block + ceil(audit_window_secs / block_interval_secs)` for chain-backed settlement; the recorded ledger height/sequence for the off-chain MVE |
| Expiry             | Deterministic deadline recorded at hold creation, using the same height/sequence trigger                                                                                    |
| Evidence window    | Deterministic close on the same trigger; resolution refused before close                                                                                                    |
| Wall-clock fields  | Observability only; never compared on a value-affecting branch                                                                                                              |
| Canonical encoding | RFC-0126 canonical serialization for every hashed preimage                                                                                                                  |
| Amount arithmetic  | Scale-0 `Dqa` and integer micro-percent; no `f64` on the value path                                                                                                         |

### §RFC-0008 Execution Class Mapping

| Operation                                                       | Class | Rationale                                                         |
| --------------------------------------------------------------- | ----- | ----------------------------------------------------------------- |
| `purchase_id` derivation, settlement hash, receipt id           | A     | Pure functions over canonical bytes                               |
| Hold creation, release, refund, partial split, slash arithmetic | A     | Consensus-relevant value transitions; identical inputs must agree |
| Window close decision                                           | A     | Deterministic height/sequence trigger                             |
| Observability timestamps                                        | B     | Wall clock recorded for telemetry, not a value condition          |

### §Error Handling

Refusals are typed and fail closed:

| Error                          | Trigger                                                            |
| ------------------------------ | ------------------------------------------------------------------ |
| `AmountInvalid`                | Non-zero scale, non-positive value, or above the policy cap        |
| `AuthorityMissing`             | Purchase creation without a resolvable authority                   |
| `AuthorityMismatch`            | Resolution authority or policy version differs from the purchase   |
| `TransitionNotAllowed`         | A transition the canonical state machine does not permit           |
| `UnauthorizedActor`            | Caller is not the recorded party for the transition                |
| `SettlementPreconditionFailed` | Any check in §Settlement Preconditions fails                       |
| `ReplayDetected`               | The persistent replay index already holds the `settlement_ref`     |
| `WindowNotClosed`              | Resolution attempted while the evidence window is open             |
| `SplitDoesNotConserve`         | A `Partial` split does not sum to the held amount                  |
| `SplitComponentInvalid`        | A `Partial` split component is negative or exceeds the held amount |
| `AuthorityUnavailable`         | The recorded authority is unavailable and no replacement exists    |

### §Observability and Operations

- Every purchase, hold, settlement, dispute, resolution and correction emits a
  typed event with its timestamp; the event set is the audit record.
- Operational views: outstanding held value, hold age distribution, purchases
  in `Frozen`, open disputes, disputed value, and slash events.
- Alerts: holds older than the policy window, a `Frozen` purchase without a
  reachable authority, projection-vs-log divergence, and a settlement missing
  its audit trail.
- Recovery reconstructs balances from `transfer_events`; it never edits the
  cache.

### §Privacy

- A dispute records a commitment (`evidence_hash`) and a reason class, never
  prompt content; the automatic-versus-manual verifiability class is derived
  from the reason class per §Authority.
- Telemetry carries event type, timestamp, amount, latency and provider
  identity only as policy allows; no PII.
- API keys remain local and never reach the orchestrator or the marketplace.
- Transfer events honor their visibility class, and the purchase record does
  not introduce a buyer-seller linkage beyond what the transaction requires.

## Performance Targets

| Operation      | Target                             | Notes                                                        |
| -------------- | ---------------------------------- | ------------------------------------------------------------ |
| Hold creation  | One transaction, no transfer event | Reservation write only                                       |
| Release        | One `TransferApplied` event        | Idempotent by `settlement_ref`                               |
| State read     | O(1) by purchase id                | Not a scan of the event log                                  |
| Reconciliation | Offline batch                      | Recomputes projection from the log; not on the purchase path |

## Implicit Assumptions Audit

| #    | Assumption                                                                      | If false                                     | Mitigation                                                                    |
| ---- | ------------------------------------------------------------------------------- | -------------------------------------------- | ----------------------------------------------------------------------------- |
| IA-1 | The vault substrate enforces at most one `TransferApplied` per `settlement_ref` | A retry can release twice                    | §Settlement Preconditions check 4 refuses until the constraint is landed      |
| IA-2 | The settlement hash binds cost and identities                                   | An arbitrary amount is recorded as verified  | §Settlement Preconditions check 1 refuses until fixed                         |
| IA-3 | A persistent replay index exists                                                | A replayed receipt is accepted               | §Settlement Preconditions check 2 refuses without persistence                 |
| IA-4 | One reservation machine exists                                                  | Two implementations disagree on a transition | §Settlement Preconditions check 5 requires reconciliation                     |
| IA-5 | A block height/sequence is available for the window                             | Two nodes close differently                  | Off-chain MVE uses its recorded ledger sequence; wall clock is not a fallback |
| IA-6 | The seller has a chain-scoped stake row for a slash                             | Slash silently does nothing                  | Refuse slashing without a stake row                                           |

## Security Considerations

| Threat                             | Mitigation                                                                            |
| ---------------------------------- | ------------------------------------------------------------------------------------- |
| Double release                     | One hold per purchase, one `TransferApplied` per `settlement_ref`, idempotent retries |
| Replay of settlement or resolution | Persistent replay index; idempotent dispute id; refuse without the store              |
| Party impersonation                | Authorization predicate on every transition against the recorded party                |
| Arbitrator capture or abandonment  | Authority recorded at creation; explicit governance replacement; no automatic outcome |
| Griefing by dispute                | Evidence window and policy bond/fee (open question); false-dispute reputation effect  |
| Timeout theft                      | Deterministic window close; refund requires an authorized resolution                  |
| Amount abuse                       | Scale-0, positive, policy-bounded validation at creation                              |
| Chain or vault mismatch            | Fail-closed vault/chain check before any transfer                                     |
| Operator error                     | Append-only correction; original event retained; projection rebuilt from log          |

## Adversarial Review

| Failure Mode                                                       | Impact                                                      | Mitigation                                                                                                                          |
| ------------------------------------------------------------------ | ----------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| Duplicate release with the same `settlement_ref`                   | Buyer is debited twice or seller paid twice                 | Persistent replay index; `transfer_events` event-type discriminator and partial unique index on `settlement_ref`; `ReplayDetected`  |
| Valid dispute does not consume the receipt                         | The same receipt is released after a full refund            | Every terminal resolution consumes the receipt and records `settlement_ref` in the replay index (I11)                               |
| Refund writes a `TransferApplied`                                  | Buyer is “refunded” while the seller also receives the hold | `Valid` releases the hold with no `TransferApplied`; separate stake slash; TV-0986-3                                                |
| Partial split does not conserve or has an invalid component        | Value is created or destroyed                               | Exact sum (`SplitDoesNotConserve`) and per-component bounds (`SplitComponentInvalid`); TV-0986-6 and TV-0986-12                     |
| Unauthorized or mismatched authority resolves                      | Held value is redirected                                    | `AuthorityRef` recorded at creation; id and policy version must match; `UnauthorizedActor` / `AuthorityMismatch`                    |
| Resolution before the evidence window closes                       | Authority rules without evidence                            | Resolution refused while `Filed` or the evidence window is open (`WindowNotClosed`); no authority override of close                 |
| Wall-clock-driven close on skewed nodes                            | Nodes disagree on release or refund                         | Deterministic height/sequence trigger; wall-clock fields are observability only; TV-0986-10                                         |
| Purchase created without an authority                              | Dispute becomes permanently unresolvable                    | Creation refused with `AuthorityMissing`; unavailable authority leaves the purchase `Frozen`, observable and governance-replaceable |
| Hold creation appends a `TransferApplied`                          | Value moves before settlement                               | Hold creation writes the reservation transition event and no `TransferApplied`; held value is the reservation                       |
| Purchase transition executes an unpermitted reservation transition | Two reservation machines disagree on state                  | §Settlement Preconditions check 5 reconciliation; `TransitionNotAllowed` until it lands                                             |

## Adversary Analysis

| ID  | Adversary              | Capability           | Goal                          | Mitigation                                                                | Residual                                                           |
| --- | ---------------------- | -------------------- | ----------------------------- | ------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| A1  | Malicious buyer        | Files disputes       | Avoid payment                 | Evidence window; authority review; reputation effect                      | Dispute bond policy unresolved                                     |
| A2  | Malicious seller       | Executes or aborts   | Take payment without delivery | Buyer dispute; valid outcome refunds and slashes                          | Quality disputes rely on manual authority                          |
| A3  | Compromised arbitrator | Resolves disputes    | Redirect held value           | Recorded authority + policy version; governance replacement; audit record | Authority key compromise is out of scope for the marketplace layer |
| A4  | Replaying relayer      | Re-submits a receipt | Double release                | Persistent replay index; unique `settlement_ref`                          | Requires the relay path to call the same guard                     |

## Economic Analysis

Holding funds creates a float and a lock on buyer capital. The protocol bears:

- capital lockup for the audit window (default 24 hours in RFC-0960 §4 for the
  AI marketplace);
- the cost of a wrong release, which must be correctable rather than silently
  retained;
- the seller's stake, which is the collateral a valid dispute slashes.

A valid dispute has two economic effects, not one: the buyer's held amount is
returned and the seller's stake is reduced. Conflating them would either leave
the buyer unpaid or leave the seller unpenalised. Partial resolution splits
only the held amount and does not slash unless a future policy says so.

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

| ID         | Property                                                   | Expected                                                                                                                                    |
| ---------- | ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| TV-0986-1  | Hold then release                                          | Projected balance decreases by the amount; one `TransferApplied` exists                                                                     |
| TV-0986-2  | Duplicate release with the same `settlement_ref`           | Refused by `ReplayDetected`; still one `TransferApplied`                                                                                    |
| TV-0986-3  | Valid dispute                                              | Buyer hold released with no `TransferApplied`; receipt consumed and `settlement_ref` in replay index; slash appended to seller stake ledger |
| TV-0986-4  | Invalid dispute                                            | One `TransferApplied` to seller; receipt consumed; outcome `CompletedAfterDispute`                                                          |
| TV-0986-5  | Partial dispute                                            | One transfer of `seller_amount_micro_octo_w`; receipt consumed; remainder released; sum equals the held amount                              |
| TV-0986-6  | Partial split sum mismatch                                 | Refused by `SplitDoesNotConserve`                                                                                                           |
| TV-0986-7  | Unauthorized transition caller                             | Refused by `UnauthorizedActor`                                                                                                              |
| TV-0986-8  | Resolution before the evidence window closes               | Refused by `WindowNotClosed`                                                                                                                |
| TV-0986-9  | Authority missing or mismatched                            | Refused at creation or resolution                                                                                                           |
| TV-0986-10 | Two nodes with skewed wall clocks at the window boundary   | Same close decision                                                                                                                         |
| TV-0986-11 | Valid dispute, then release with the same `settlement_ref` | Refused by `ReplayDetected`; no second transfer, refund or slash                                                                            |
| TV-0986-12 | Partial component negative or above the held amount        | Refused by `SplitComponentInvalid`                                                                                                          |

## Alternatives Considered

- **Discovery-only end state.** Keep the facade `put`/`cheapest`/ranking and
  never hold funds. This remains a valid decision for the RFC owner, but it
  leaves RFC-0900 §Escrow Flow unimplemented and the marketplace unable to
  settle. This RFC specifies the funds path for the owner to accept or reject.
- **Custody inside `Marketplace`.** Directly gives the facade a ledger and a
  clock. Rejected: it puts value-affecting state inside a discovery index and
  breaks dependency direction.
- **Existing `Escrow` state machine as the purchase record.** Rejected: it
  lacks `Partial`, the investigation stage, timestamps, reason class, outcome
  discrimination and amount validation; extending it in place would carry a
  conflated terminal state into a money path.
- **Corrections by updating balances in place.** Rejected by RFC-0960: history
  is append-only and the projection is derived from events.

## Implementation Phases

1. **Phase 0 — decisions.** The RFC owner accepts or rejects funds-in-scope and
   resolves this RFC's Open Questions.
2. **Phase 1 — substrate gates.** Bind cost and identities to the settlement
   hash; wire the vault/chain check; require the persistent replay store;
   repair `transfer_events` discriminators and uniqueness; reconcile the
   reservation machines; persist reservations. No value moves in this phase.
3. **Phase 2 — holds and release.** Implement the orchestrator, `Purchase`,
   `AuthorityRef`, amount validation, hold, release, refund and audit window.
4. **Phase 3 — disputes and slashing.** Add the investigation window,
   `Partial`, reason classes, evidence commitments, authority resolution and
   chain-scoped slash.
5. **Phase 4 — operations and corrections.** Telemetry, reconciliation,
   `TransferCorrected` workflow, and alerts for frozen purchases and aged holds.
6. **Phase 5 — facade entry points.** Expose purchase entry points from the CLI
   and served path only after Phases 1–4 hold; update the deferred missions and
   the RFC-owner decision record.

## Key Files to Modify

| File                                                                        | Change                                                                     |
| --------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| `crates/quota-router-core/src/marketplace/mod.rs`                           | Keep discovery read-only; no custody surface added                         |
| `crates/quota-router-core/src/marketplace/escrow.rs`                        | Replace or retire the inert escrow as the funds path lands                 |
| `crates/quota-router-core/src/marketplace/slashing.rs`                      | Supply chain-scoped slash effect inputs                                    |
| `crates/quota-router-core/src/task_market/`                                 | Reuse the purchase record for task-market settlement                       |
| `crates/quota-router-sm-engine/src/`                                        | Reconcile the reservation machine with RFC-0014 and RFC-0960               |
| `crates/octo-settlement-core/src/reservation.rs`                            | Align the canonical reservation state with RFC-0960 and RFC-0014           |
| `crates/quota-router-storage/src/settlement_verify.rs` and settlement paths | Wire the settlement preconditions into the live path                       |
| `crates/octo-vault/migrations/`                                             | Enforce transfer-event invariants and persist reservations                 |
| `crates/octo-vault/src/`                                                    | Provide vault, reservation and transfer-event primitives                   |
| New custody orchestrator module in the quota-router layer                   | Own the purchase lifecycle, hold, settlement, dispute and correction paths |

## Future Work

- A wire transport and payload kinds for purchase, dispute and resolution
  messages.
- On-chain escrow as a contract (RFC-0900 Phase 2).
- Cryptographic proof of response quality for disjoint disputes in place of
  manual authority review.
- Cross-chain slashing coordination, which RFC-0900 leaves to a separate RFC.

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

| Version | Date       | Status | Changes                                                                                                                                                                                                    |
| ------- | ---------- | ------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1.0   | 2026-12-21 | Draft  | Initial Draft: custody boundary, purchase and dispute state machines, ledger invariants, settlement preconditions, authority, amount validation, determinism, security, privacy and implementation phases. |

## Related RFCs

- RFC-0900 — AI Quota Marketplace Protocol
- RFC-0918 — Inference Task Market
- RFC-0959 — Ask Settlement Chain
- RFC-0959-A1 — Market Delivery Envelope
- RFC-0960 — Grand Design: Vaults, Capabilities, Reservations
- RFC-0014 — Settlement Substrate
- RFC-0862 — Writer Election Bootstrap (spend-ledger atomicity)
- RFC-0126 — Canonical Serialization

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
   Phase 2, or remain local until on-chain settlement exists?
6. Is the audit-window default for AI marketplace settlements (24 hours in
   RFC-0960 §4) adopted unchanged, or does the marketplace set its own default?

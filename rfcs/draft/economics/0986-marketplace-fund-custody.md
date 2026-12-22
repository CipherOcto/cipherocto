# RFC-0986 (Economics): Marketplace Fund Custody and Escrow Settlement

## Status

Draft (v0.10.0)

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @mmacedoeu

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

This RFC builds on RFC-0900's settlement and dispute model, RFC-0959's
settlement receipt, RFC-0960's vaults, reservations and event log, and
RFC-0014's settlement substrate with the RFC-0014-v2 receipt-id amendment whose
carrier is reconciled in §Settlement Preconditions.

## Dependencies

**Requires:**

- RFC-0900 — marketplace settlement model, escrow flow, dispute outcomes,
  dispute evidence classes and slashing model.
- RFC-0959 — settlement receipt, settlement hash, and replay defense.
- RFC-0959-v2.7 — `SettlementEnvelope` burn_event wire form and the
  `cost_micro_octo_w` DQA(12) column migration; cost is `Dqa` project-wide per
  RFC-0105 and RFC-0959-v2.8, and the base RFC-0959 `MicroOCTO_W` wording is
  superseded (Drift, left unedited in the accepted text).
- RFC-0959-v2.8 — greenfield `SettlementEvent` (`settlement_id`, `cost_asset_id`,
  `evidence_ref`, `governance_signature`); reconciled in §Settlement
  Preconditions check 1 as a distinct type, not the marketplace receipt.
- RFC-0960 — vaults, reservations, `transfer_events`, audit window and the
  event-sourced ledger.
- RFC-0960-v37 — vault balance projection substrate: pins the `v014`
  `transfer_events` schema as invariant with a 32-byte `event_id` (`BLOB(32)`,
  PK `(chain_id, event_id)`) and models corrections as `Vec<[u8; 32]>`; this
  RFC's `original_event_id` and `correction` fold use that 32-byte event id.
- RFC-0014 — the frozen settlement substrate and reservation state machine.
- RFC-0014-v2 — settlement substrate amendment pinning the `ReceiptId(pub u64)`
  parser form named in the check 5 reconciliation.
- RFC-0010 — canonical OctoID identifier codec and DID parsing.
- RFC-0105 — deterministic quant arithmetic and the scale-0 `Dqa` type.
- RFC-0126 — deterministic serialization for every hashed preimage.
- RFC-0013 — governance substrate proposal and policy types.
- RFC-0009 — identity evolution: `AlgorithmId` for
  `GovernanceActionProof.governance_algorithm_id`.
- RFC-0968 — reputation registry: `GovernanceSigner`, `GovernanceSnapshot`,
  `GovernanceRegistry`, `verify_governance_signature` and `GOVERNANCE_QUORUM`.
- RFC-0008 — deterministic AI execution classes and the §RFC-0008 Execution
  Class Mapping table.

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
| G4   | Value is conserved across hold, release, refund, partial split and slash              | Available balance equals the event-log projection minus active holds; a partial split sums to the held amount exactly               |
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
| The `octo-network` served router has no dependency on `quota-router-core` or `quota-router-storage`; `quota-router-cli` has the edge but makes no `Marketplace` façade call                                                                       | `missions/deferred/the-settlement-path-records-but-never-settles.md`                         |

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

| Role                 | Identifier                                                                                                                                                             | Authority Scope                                                                                                                                    | Lifecycle                                                                                                                                                                              | Source/Ref                                 |
| -------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------ |
| `Marketplace`        | `crates/quota-router-core/src/marketplace/mod.rs` (`Marketplace`)                                                                                                      | none over value; read/discovery only                                                                                                               | stateless per listing lookup; keeps listings, book and reputation                                                                                                                      | `marketplace/mod.rs`                       |
| Custody orchestrator | `CustodyOrchestrator` (Layer C component; owns `Purchase`, `Dispute`, `AuthorityRef` records)                                                                          | write over purchases, holds, settlement invocation and dispute routing                                                                             | stateful: owns the purchase lifecycle                                                                                                                                                  | RFC-0986 §Lifecycle Requirements           |
| Buyer                | canonical DID string                                                                                                                                                   | write: initiate, cancel before execution, file dispute                                                                                             | participant per purchase                                                                                                                                                               | RFC-0010                                   |
| Seller               | canonical DID string                                                                                                                                                   | write: begin execution, submit settlement receipt for attachment                                                                                   | participant per purchase                                                                                                                                                               | RFC-0010                                   |
| Arbitrator authority | `AuthorityRef { authority_id, policy_version, kind }` (kind `Automatic` or `ManualOrGovernance`)                                                                       | write: resolve a dispute within a class its kind admits                                                                                            | named at purchase creation; replaceable only by governance                                                                                                                             | RFC-0986 §Authority                        |
| Vault substrate      | RFC-0960 `Vault` / `transfer_events`                                                                                                                                   | write over value and the append-only log                                                                                                           | vault `Active`/`Frozen` per RFC-0960                                                                                                                                                   | RFC-0960 §2.1, §2.5                        |
| Slashing ledger      | `(chain_id, provider_id)` row                                                                                                                                          | write over seller stake                                                                                                                            | per-chain stake and offense rows                                                                                                                                                       | RFC-0900 §Slash Ledger Substrate           |
| Governance           | `GovernanceActionProof` (`governance_algorithm_id`, `signers`, `snapshot`, `governance_set_hash`; `GOVERNANCE_QUORUM = 3` active signers)                              | write: replace an unavailable authority; order a correction; read: access buyer/seller DIDs with a fresh proof-holder challenge                    | proof bound to `authority_replacement_digest`, `transfer_correction_digest` or `record_access_digest` and snapshot; replacement recorded per purchase; read access audited and alerted | RFC-0968 §28, RFC-0013                     |
| Access verifier      | `CustodyOrchestrator` read-access verifier (issues challenge nonces, persists issued-nonce state, verifies presenter key possession and current active-set membership) | read: verify a governance signer's record-access request; no write over value                                                                      | stateful across restarts (persisted issued-nonce state); per access request                                                                                                            | RFC-0986 §Privacy                          |
| Policy configuration | marketplace policy parameters (`amount_cap`, the eight window/interval parameters, `audit_retention_secs`)                                                             | read: bounds purchases at `Initiated` creation and is captured on the record as `amount_cap_micro_octo_w`; no write over value or existing records | set outside this RFC by the deployment owner; a change applies only to purchases created after it                                                                                      | RFC-0986 §Data Structures, Open Question 8 |
| Deployment owner     | deployment policy configuration (sets marketplace policy parameters outside this RFC)                                                                                  | write: set marketplace policy parameters; no write over value, purchases, holds or existing records                                                | deployment-scoped; a change applies only to purchases created after it                                                                                                                 | RFC-0986 §Data Structures, IA-12           |
| Hosting deployment   | deployment hosting the custody orchestrator (supplies the authenticated caller context)                                                                                | none over value; read: authenticate the caller's DID and pass it to the orchestrator with the request                                              | deployment-scoped; per request                                                                                                                                                         | RFC-0986 §Lifecycle Requirements, IA-11    |
| Event-log projector  | RFC-0960-v37 event-log projector (`transfer_events` → balance projection cache)                                                                                        | write: update the balance projection cache only; no write over `transfer_events`, purchases or holds                                               | per-chain, rebuildable from the event log                                                                                                                                              | RFC-0960-v37 §2.2, RFC-0986 §Balance       |

### Authority Actions

| Action                                                         | Granting role                               | Scope | Expiry                                    | Audit trail                                                                                                                   |
| -------------------------------------------------------------- | ------------------------------------------- | ----- | ----------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| Create purchase (`→ Initiated`)                                | `Buyer`                                     | write | single purchase                           | Purchase creation record and transition event                                                                                 |
| Create hold (`Initiated → Reserved`)                           | `Buyer`                                     | write | single purchase                           | Purchase transition event                                                                                                     |
| Cancel purchase (`Initiated` / `Reserved` → `Cancelled`)       | `Buyer`                                     | write | before hold or `hold_deadline_height`     | Purchase transition event                                                                                                     |
| Begin execution (`Reserved → Executing`)                       | `Seller`                                    | write | single purchase                           | Purchase transition event; records `executing_height` and `execution_deadline_height`                                         |
| Attach settlement receipt (`Executing → Settled`)              | `Seller`                                    | write | `execution_deadline_height`               | Purchase transition event; `settlement_ref` attached                                                                          |
| Clean release to seller (`Settled` / `Auditable` → `Released`) | `Custody orchestrator`                      | write | single purchase                           | `TransferApplied` event with `settlement_ref`                                                                                 |
| Submit dispute (`→ Frozen`)                                    | `Buyer`                                     | write | audit window or `Executing`               | Dispute record and transition event                                                                                           |
| Resolve dispute (`Frozen → Released`)                          | `Arbitrator authority`                      | write | single dispute                            | Resolution with authority id and policy version                                                                               |
| Slash seller stake                                             | `Arbitrator authority`                      | write | chain-scoped stake row                    | Slash ledger event                                                                                                            |
| Replace authority                                              | `Governance`                                | write | one purchase or dispute                   | `AuthorityReplacement` event with `GovernanceActionProof`, old and new `AuthorityRef`                                         |
| Correct an applied transfer                                    | `Governance`                                | write | correction window after release           | `TransferCorrected` event referencing the original and the proof                                                              |
| Read buyer/seller DIDs on a purchase or dispute                | `Governance` (checked by `Access verifier`) | read  | single-use challenge at the access height | Access audit event (record id, signer pubkey, height, decision); `GovernanceActionProof` quorum 3 over `record_access_digest` |

### Role Transitions

Roles in this RFC are fixed for the lifetime of a purchase: the buyer and
seller are set at creation. The arbitrator authority changes only through an
`AuthorityReplacement` event carrying a valid `GovernanceActionProof`; after a
replacement, the last `replacement` in `authority_history` is the active
`AuthorityRef` until replaced again. No role self-elevates, and no role
inherits another role's authority.

| Transition                                              | Trigger                                                                                                                                                                                                                                   | Deterministic? | Side Effects                                                                                                                                              | Signing Requirement                                                                                   |
| ------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| Buyer creates the purchase (`→ Initiated`)              | validated buyer caller, amount, authority, vaults, chain and `purchase_id` uniqueness                                                                                                                                                     | Yes            | create `Initiated` record; record `created_height`, `initiated_deadline_height` and captured `amount_cap_micro_octo_w`; no value moves                    | buyer identified                                                                                      |
| Buyer creates the hold (`Initiated → Reserved`)         | validated seller stake row and buyer balance; checks 3–6 pass (checks 1–2 do not apply: no settlement receipt exists at hold time); `height < initiated_deadline_height`                                                                  | Yes            | create active hold; acquire seller stake lock; set `reservation_id`, `reserved_height` and `hold_deadline_height`                                         | buyer request authorized by the orchestrator                                                          |
| Buyer cancels before hold (`Initiated → Cancelled`)     | buyer cancels before hold                                                                                                                                                                                                                 | Yes            | set outcome `Cancelled`; no value moves                                                                                                                   | buyer identified                                                                                      |
| Buyer cancels before execution (`Reserved → Cancelled`) | buyer cancels at `height < hold_deadline_height`                                                                                                                                                                                          | Yes            | release hold; release this purchase's stake lock; outcome `Cancelled`                                                                                     | buyer identified                                                                                      |
| Seller begins execution (`Reserved → Executing`)        | seller at `height < hold_deadline_height`                                                                                                                                                                                                 | Yes            | record `executing_height` and `execution_deadline_height`                                                                                                 | seller identified                                                                                     |
| Seller settles (`Executing → Settled`)                  | checks 1–2 pass at `height < execution_deadline_height`; receipt not already in the replay index or attached to another purchase                                                                                                          | Yes            | attach `settlement_ref` in one transaction with the replay recheck and non-null unique-constraint write; record `settled_height` and `audit_close_height` | seller identified                                                                                     |
| Buyer files dispute (`→ Frozen`)                        | from `Executing` before deadline or `Auditable` at `height < audit_close_height`; `reason_class` admissible for the active `AuthorityRef.kind`                                                                                            | Yes            | purchase `Frozen`; dispute `Filed`; record `disputed_height`, `filed_height`, `evidence_close_height` and `authority_unavailable_height`                  | buyer identified (else `UnauthorizedActor`); admissible `reason_class` (else `ReasonClassNotAllowed`) |
| Active authority resolves (`Frozen → Released`)         | ruling at or after `evidence_close_height`; `resolution.resolved_height == height`                                                                                                                                                        | Yes            | apply outcome effects atomically; record `resolved_height` and `released_height = resolved_height`; release this purchase's stake lock                    | active authority matched to the active `AuthorityRef`                                                 |
| Governance replaces authority                           | unavailable authority at/after `authority_unavailable_height`, `replaced_at_height == height`, `replacement != previous`, replacement configured with matching kind                                                                       | Yes            | append `AuthorityReplacement`; active authority becomes `replacement`                                                                                     | `GovernanceActionProof` quorum over `authority_replacement_digest`                                    |
| Governance corrects an applied transfer                 | purchase in state `Released` (else `TransitionNotAllowed`); inside `[released_height, correction_close_height]`, `corrected_at_height == height`, no prior correction of `(chain_id, original_event_id)`, fields match the original event | Yes            | append `TransferCorrected`; original event stays but is voided for the balance projection; outcome unchanged                                              | `GovernanceActionProof` quorum over `transfer_correction_digest`                                      |

Role-state transitions (the purchase transitions above proceed alongside
these role states):

| Role                 | From        | To          | Trigger                                                                  | Deterministic?         | Side Effects                                                                                    | Signing Requirement                                                |
| -------------------- | ----------- | ----------- | ------------------------------------------------------------------------ | ---------------------- | ----------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| Arbitrator authority | Available   | Unavailable | `height >= authority_unavailable_height` with no replacement appended    | Yes                    | resolutions refused `AuthorityUnavailable`; purchase stays `Frozen`; no automatic outcome       | n/a (deterministic trigger)                                        |
| Arbitrator authority | Unavailable | Replaced    | valid `AuthorityReplacement` at `height >= authority_unavailable_height` | Yes                    | `replacement` becomes the active `AuthorityRef`; `authority_history` appended                   | `GovernanceActionProof` quorum over `authority_replacement_digest` |
| Governance signer    | Active      | Retired     | RFC-0968 governance snapshot rotation at a recorded height               | Determined by RFC-0968 | signer fails `lookup_at_snapshot` at later snapshots; cannot sign future proofs or read records | n/a (identity layer, RFC-0968)                                     |

### Out-of-Scope Roles

Vault key custodians, chain validators and block producers are outside this
RFC's authority model; this RFC depends on the vault and chain substrate they
operate. Their behaviour is a substrate precondition, not a marketplace role.
Relayers and node operators likewise hold no marketplace authority: a relayer is
an untrusted transport that may carry or re-submit the seller's signed
settlement receipt, but the `Executing → Settled` caller predicate still
requires the authenticated caller identity to be `purchase.seller`, and
re-submission is bounded by the persistent replay index and the idempotent
refusal paths (A4, A9); a node operator cannot change a transition outcome, a
window or a balance projection outside the deterministic rules in this RFC.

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
the off-chain MVE; value-affecting branches compare heights only. The two
domains are not interchangeable: `GovernanceSnapshot.block_height` is a chain
block height, so governance snapshot freshness (§Authority) compares chain
block heights on both sides and an off-chain MVE action whose `height` is its
recorded ledger sequence has no block height to compare and is refused
`GovernanceSnapshotStale`; the ledger sequence is never compared with
`snapshot.block_height`.

```rust
type PurchaseId = [u8; 32];
type SettlementReceiptId = [u8; 32]; // RFC-0959 SettlementReceiptEnvelope.receipt_id; distinct from RFC-0014-v2 ReceiptId(pub u64) and RFC-0959-v2.8 SettlementId([u8;32])
type ReservationId = [u8; 32];    // RFC-0960 reservation id

pub enum AuthorityKind {
    Automatic,
    ManualOrGovernance,
}

pub struct AuthorityRef {
    pub authority_id: String,      // DID of the dispute authority
    pub policy_version: u32,       // authority policy version resolved at purchase creation
    pub kind: AuthorityKind,       // resolved from the configured authority at this policy version
}

// RFC-0009 algorithm id; RFC-0968 GovernanceSigner, GovernanceSnapshot and
// verify_governance_signature. This is the generic action proof, not the
// recorder-shaped RFC-0968 GovernanceProof.
pub struct GovernanceActionProof {
    pub governance_algorithm_id: AlgorithmId,
    pub signers: Vec<GovernanceSigner>, // exactly GOVERNANCE_QUORUM = 3, sorted ascending by pubkey
    pub snapshot: GovernanceSnapshot,
    pub governance_set_hash: [u8; 32],
}

pub struct AuthorityReplacement {
    pub previous: AuthorityRef,
    pub replacement: AuthorityRef,
    pub governance_set_hash: [u8; 32],
    pub replaced_at_height: u64,
    pub proof: GovernanceActionProof,
}

pub struct TransferCorrection {
    pub purchase_id: PurchaseId,
    pub chain_id: [u8; 32],          // chain of the original transfer event
    pub settlement_ref: Option<SettlementReceiptId>, // None for a pre-settlement transfer
    pub original_event_id: [u8; 32], // v014 transfer_events.event_id (BLOB(32))
    pub from_vault_id: [u8; 32],
    pub to_vault_id: [u8; 32],
    pub amount_micro_octo_w: Dqa,
    pub corrected_at_height: u64,
    pub proof: GovernanceActionProof,
}

pub struct Purchase {
    pub purchase_id: PurchaseId,
    pub listing_ref: [u8; 32],     // ask / listing reference
    pub chain_id: [u8; 32],        // chain the vaults and chain-scoped stake row live on
    pub buyer: String,             // buyer DID
    pub seller: String,            // seller DID
    pub buyer_vault_id: [u8; 32],  // buyer-owned OCTO-W vault on chain_id
    pub seller_vault_id: [u8; 32], // seller-owned OCTO-W vault on chain_id
    pub buyer_cap_root_hash: [u8; 32], // capability root bound to the buyer's settlement
    pub invocation_hash: [u8; 32],     // settlement-event invocation binding derived from purchase_id
    pub authority: AuthorityRef,   // original authority; active authority is the last replacement, if any
    pub authority_history: Vec<AuthorityReplacement>, // append-only
    pub amount_micro_octo_w: Dqa,  // scale = 0, value > 0
    pub amount_cap_micro_octo_w: Dqa, // policy cap captured at Initiated creation; scale = 0
    pub reservation_id: Option<ReservationId>, // None until Initiated to Reserved creates the hold reservation
    pub settlement_ref: Option<SettlementReceiptId>,
    pub applied_event_ids: Vec<[u8; 32]>, // event_id of each TransferApplied appended for this purchase
    pub visibility: Visibility,    // RFC-0960 visibility class; defaults to Private
    pub hold_window_secs: u64,
    pub execution_window_secs: u64,
    pub audit_window_secs: u64,
    pub evidence_window_secs: u64,
    pub correction_window_secs: u64,
    pub authority_unavailable_secs: u64,
    pub block_interval_secs: u64,
    pub governance_snapshot_max_age_blocks: u64,
    pub purchase_nonce: u64,       // unique per buyer; distinguishes repeated purchases of one listing
    pub created_height: u64,
    pub reserved_height: Option<u64>,
    pub executing_height: Option<u64>,
    pub settled_height: Option<u64>,
    pub disputed_height: Option<u64>,
    pub released_height: Option<u64>,
    pub initiated_deadline_height: Option<u64>,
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
    pub authority_unavailable_height: u64, // stored at filing; never recomputed from policy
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
  canonical serialization of the ordered tuple `(listing_ref, chain_id, buyer,
seller, authority.authority_id, authority.policy_version, amount_micro_octo_w,
purchase_nonce)`, and the tuple order is normative. The domain bytes are
  concatenated directly without a length prefix.
- `invocation_hash = BLAKE3("cipherocto/marketplace/purchase-invocation/v1" || purchase_id)`,
  where `purchase_id` is the 32 raw bytes derived above and the domain bytes are
  concatenated directly with no length prefix; the field is recorded at
  purchase creation and is immutable. The orchestrator supplies
  `purchase.invocation_hash` as the RFC-0959 `SettlementEvent.invocation_hash`
  when it invokes settlement for the purchase, and check 1 requires the live
  event's `invocation_hash` to equal `purchase.invocation_hash`. Because
  `purchase_id` is unique (`DuplicatePurchase`), no two purchases share an
  invocation binding.
- `dispute_id = BLAKE3(domain || encode(tuple))`, where `domain` is the UTF-8
  bytes `cipherocto/marketplace/dispute/v1`, the tuple is `(purchase_id,
raised_by, reason_class_tag, evidence_hash)`, and `reason_class_tag` is the
  1-byte discriminant in declaration order: `Timeout = 0`, `ProviderError = 1`,
  `LatencyHigh = 2`, `GarbageResponse = 3`, `FailedResponse = 4`.
- Tuple element encodings are exact and inline: a `[u8; 32]` field is raw 32
  bytes with no length prefix; a `String` is RFC-0126 `u32_be(utf8_len) || utf8`;
  `u32` and `u64` are big-endian fixed width; a `Dqa` is the 16-byte RFC-0105
  `DqaEncoding` `[value:i64_be][scale:u8][0x00;7]`; an `Option<T>` is the
  RFC-0126 `0x00` `None` byte or `0x01` followed by `T`; a `reason_class_tag` is
  one raw byte. Byte-exact identifier vectors are TV-0986-30.
- `amount_micro_octo_w`, `buyer_refund_micro_octo_w` and
  `seller_amount_micro_octo_w` MUST be scale-0 `Dqa` values (RFC-0105); a value
  with a non-zero scale is refused.
- `amount_micro_octo_w` MUST be greater than zero and MUST NOT exceed the
  policy cap resolved and captured on the record as `amount_cap_micro_octo_w`
  at purchase creation. The cap is a policy parameter; this RFC does not fix a
  constant. A policy cap change after creation does not alter an existing
  purchase's cap or re-check its amount.
- `buyer_refund_micro_octo_w` and `seller_amount_micro_octo_w` MUST each be
  scale-0 and strictly positive (`> 0`) and MUST NOT exceed
  `amount_micro_octo_w`. A negative, zero, non-scale-0 or out-of-range component
  is refused with `SplitComponentInvalid`.
- `authority.authority_id` MUST be non-empty at purchase creation and
  `(authority_id, policy_version)` MUST resolve to a configured authority with
  an `AuthorityKind`; the resolved kind is stored in `AuthorityRef.kind` and a
  stored kind that differs from the configured resolution is refused
  `AuthorityMismatch`. A purchase created without a resolvable authority is
  refused `AuthorityMissing`. `authority_history` is append-only; the active
  authority is the last entry's `replacement`, or `authority` when the history
  is empty, and an `AuthorityReplacement.previous` MUST equal the active
  `AuthorityRef`.
- Window parameters are captured at purchase creation:
  `hold_window_secs`, `execution_window_secs`, `audit_window_secs`,
  `evidence_window_secs`, `correction_window_secs`,
  `authority_unavailable_secs`, `block_interval_secs` and
  `governance_snapshot_max_age_blocks` are copied from policy when the
  `Initiated` record is created and stored on `Purchase`; the resolved policy
  cap is likewise captured as `amount_cap_micro_octo_w`; `Dispute` copies
  `evidence_window_secs` from the `Purchase` at filing. Every deadline formula,
  window-close check, correction-window check, amount re-validation and
  governance snapshot freshness check reads these stored values and never the
  policy in force at the transition height; a policy change after creation does
  not alter an existing purchase's windows, cap or deadlines.
- Every deadline is stored at the transition that starts its window, so a node
  holding the persisted record never recomputes a deadline from a clock. The
  stored `hold_window_secs`, `execution_window_secs`, `block_interval_secs`,
  `governance_snapshot_max_age_blocks`, `evidence_window_secs`, and
  `authority_unavailable_secs` are positive (zero is refused `PolicyInvalid`,
  below). With
  `ceil_div(a, b) = ((a as u128 + b as u128 - 1) / b as u128)` computed in
  `u128`, a creation validates every duration quotient
  `ceil_div(window_secs, block_interval_secs)` for the hold, execution, audit,
  evidence, correction and authority-unavailable windows and the
  `initiated_deadline_height` sum against `u64`; a quotient that does not fit
  in `u64`, or an `initiated_deadline_height` sum that overflows `u64`, is
  refused `PolicyInvalid` at creation before any state is written. Each later
  transition validates its own anchor height addition (for example
  `reserved_height + ceil_div(hold_window_secs, block_interval_secs)` at hold
  creation or `settled_height + ceil_div(audit_window_secs,
block_interval_secs)` at settlement) and refuses `PolicyInvalid` before any
  state change when the addition overflows `u64`; a future-anchored formula is
  not evaluated at creation because its anchor height is not yet known.
  - `initiated_deadline_height = created_height + ceil_div(hold_window_secs, block_interval_secs)`,
    recorded at `Initiated` creation
  - `hold_deadline_height = reserved_height + ceil_div(hold_window_secs, block_interval_secs)`
  - `execution_deadline_height = executing_height + ceil_div(execution_window_secs, block_interval_secs)`
  - `audit_close_height = settled_height + ceil_div(audit_window_secs, block_interval_secs)`
  - `evidence_close_height = max(filed_height + ceil_div(evidence_window_secs, block_interval_secs), execution_deadline_height)`
    for a dispute filed from `Executing`, and
    `filed_height + ceil_div(evidence_window_secs, block_interval_secs)` for a
    dispute filed from `Auditable`; the `Executing` form cannot close before
    the execution deadline, so a `Timeout` ruling never precedes that deadline.
  - `correction_close_height = released_height + ceil_div(correction_window_secs, block_interval_secs)`
  - `authority_unavailable_height = evidence_close_height + ceil_div(authority_unavailable_secs, block_interval_secs)`,
    computed when the dispute is filed and stored on the `Dispute` record; no
    later transition recomputes it from policy, and the rights it unlocks are
    stated in §Authority.
- `PolicyInvalid` is also refused at purchase creation when any duration
  quotient or the `initiated_deadline_height` sum is not representable in `u64`
  as stated above, and at a later transition when that transition's anchor
  addition is not representable in `u64`, or when `hold_window_secs`,
  `execution_window_secs`, `evidence_window_secs`,
  `authority_unavailable_secs`, `block_interval_secs` or
  `governance_snapshot_max_age_blocks` is zero. A zero `hold_window_secs` or
  `execution_window_secs` would make `Reserved → Executing`,
  `Reserved → Cancelled` or `Executing → Settled` unreachable at their stated
  strict-inequality boundaries, so no immediate-expiry variant exists; only
  `audit_window_secs = 0` has the defined direct-release semantics (TV-0986-15).
- A `Purchase` record is created in `Initiated` before any hold (§Algorithms
  purchase creation): creation sets `created_height == height`, `created_at_unix`
  (observability), `reservation_id = None`, `settlement_ref = None`,
  `applied_event_ids = []`, `authority_history = []`, the captured window
  parameters above, `amount_cap_micro_octo_w = resolved policy cap`,
  `initiated_deadline_height = Some(created_height +
ceil_div(hold_window_secs, block_interval_secs))`, and every other deadline,
  transition-height and outcome field `None`. The `Initiated → Reserved` hold
  transaction creates the reservation and sets `reservation_id = Some(...)`,
  `reserved_height` and `hold_deadline_height`; a purchase cancelled from
  `Initiated` never has a reservation. An `Initiated` purchase holds no
  reservation and no stake lock; if no hold is created it expires at
  `initiated_deadline_height` (`Initiated → Expired`, outcome `Expired`).
- `visibility` defaults to `Private`. A purchase or dispute record's visibility
  MUST be no broader than the narrowest visibility of its `transfer_events`
  rows, and reads expose the buyer and seller DIDs only to those two parties,
  the active authority, and an authenticated governance signer presenting a
  valid `GovernanceActionProof` bound to that purchase or dispute via
  `record_access_digest` (§Authority) with a fresh proof snapshot, current
  active-set membership at the access height, a fresh presenter key-possession
  signature and a recorded access audit event (§Privacy).
- `applied_event_ids` is append-only and records the 32-byte
  `transfer_events.event_id` of each `TransferApplied` appended for this
  purchase (at most one under the paths in this RFC); each id is recorded
  atomically with the event append. A correction's `original_event_id` MUST be
  an element of the referenced `purchase_id`'s `applied_event_ids`, so "of this
  purchase" resolves to that recorded membership and does not depend on event
  fields a pre-settlement transfer lacks.
- `original_event_id` is the 32-byte `transfer_events.event_id` (`BLOB(32)`,
  PK `(chain_id, event_id)` per RFC-0960-v37 and the landed `v014` schema), not
  a `u64` sequence number; the correction replay key is `(chain_id,
original_event_id)`. The `v014` schema has no `original_event_id` column (its
  `corrections` column is a `BLOB`), so correction uniqueness is enforced by
  the `transfer_corrections` companion table created by
  `crates/octo-vault/migrations/v016__create_transfer_corrections.sql` with
  primary key `(chain_id, original_event_id)` (§Algorithms, Correction; check
  4).
- `evidence_hash` is a commitment to evidence. Prompt content, API keys and
  raw request bodies MUST NOT be stored in `Dispute`.

### §Lifecycle Requirements

`PurchaseState` is a marketplace-level record; it does not replace
`ReservationState`. The canonical reservation machine remains RFC-0960 §2.3 /
RFC-0014. RFC-0014 and RFC-0960 disagree on several points:

- RFC-0014 permits only `Auditable → Frozen`; RFC-0960 §4's coupling text
  writes `Settled → Frozen` and its diagram draws `Frozen → Dispute → Rollback
or Uphold`;
- RFC-0014 draws `Frozen` as terminal (`Frozen --> [*]: dispute upheld` and
  `Frozen --> [*]: dispute rolled back`), while RFC-0960 §4 has `Frozen`
  proceed through `Dispute` to `Rollback` or `Uphold`;
- RFC-0014's transition table omits the zero-window `Settled → Released` that
  RFC-0960 §4 defines;
- RFC-0960 §4 records state transitions as `ReservationUpdated` events in
  `transfer_events`, while the landed `transfer_events` schema has no
  event-type discriminator; and
- RFC-0960 §2.4/§4 says a `Frozen → Dispute → Rollback` does **not** consume
  the settlement receipt, while this RFC requires every terminal resolution,
  including `Valid`, to consume it (I11, §Algorithms).

For marketplace purchases, this RFC **supersedes RFC-0960 §2.4 and §4 on
receipt consumption**: every terminal resolution of a purchase that has a
settlement receipt consumes it and records `settlement_ref` exactly once in the
persistent replay index, including `Valid` with no `TransferApplied`. A dispute
filed from `Executing` has no settlement receipt yet and consumes none
(§Pre-settlement disputes). Check 5 records that reconciliation. Otherwise,
until check 5 passes, the check is closed: every operation whose side effect
requires a reservation transition listed in §Settlement Preconditions check 5 is
refused with `SettlementPreconditionFailed` before any state change. The purchase record carries the marketplace state and
outcome, no reservation transition is executed, and the `Side Effects` column
below names the intended reservation effect subject to that reconciliation.
Hold creation records no `TransferApplied` event.

Purchase lifecycle:

```mermaid
stateDiagram-v2
  [*] --> Initiated: buyer selects a listing
  Initiated --> Reserved: hold created
  Initiated --> Cancelled: buyer cancels before hold
  Initiated --> Expired: initiation deadline reached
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
from `Auditable` at `height < audit_close_height`, or from `Executing` at
`height < execution_deadline_height`; a zero-window settlement has no audit
dispute window. Window boundaries are disjoint: at
`height == initiated_deadline_height` the deterministic `Initiated → Expired`
expiry takes precedence and `Initiated → Reserved` and `Initiated → Cancelled`
are refused `TransitionNotAllowed`; at
`height == audit_close_height` the deterministic `Auditable → Released` close
takes precedence and a dispute is refused `TransitionNotAllowed`; at
`height == hold_deadline_height` the deterministic `Reserved → Expired` expiry
takes precedence and `Reserved → Executing` and `Reserved → Cancelled` are
refused `TransitionNotAllowed`; at `height == execution_deadline_height` the
deterministic `Executing → Expired` expiry takes precedence and
`Executing → Settled` and a dispute from `Executing` are refused
`TransitionNotAllowed`. A release, expiry or close is never blocked by a
same-height competing action.

**Mapping to RFC-0900 §State Machines.** The RFC-0900 names map onto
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
is not introduced by this RFC (§Compatibility). The caller's identity is
established by the hosting deployment's authenticated caller context (a DID
authenticated with its RFC-0010 key, by request signature or a verified
session) and passed to the orchestrator with the request. The authorization
predicate compares that authenticated DID with the recorded buyer or seller, or
with the active `AuthorityRef.authority_id` for a resolution; any caller
mismatch, any unauthenticated caller, and any deployment that cannot supply an
authenticated caller identity is refused `UnauthorizedActor` before any state
change (assumption IA-11, TV-0986-7). The recorded `Resolution` is then checked
against the active `AuthorityRef`: an `authority_id` or `policy_version`
mismatch, or a stored/configured kind mismatch, is refused `AuthorityMismatch`
(§Authority, TV-0986-28).

| From        | To          | Trigger                                                                                                                                                                                           | Deterministic? | Side Effects                                                                                                                                                                                                                                                                                                                                                     | Signing Requirement                                                                                   |
| ----------- | ----------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| `Initiated` | `Reserved`  | buyer creates the hold with validated seller stake row, buyer balance and checks 3–6 at `height < initiated_deadline_height` (checks 1–2 do not apply: no settlement receipt exists at hold time) | Yes            | create active reservation hold and its reservation transition event, acquire seller stake lock, set `reservation_id`; no `TransferApplied`                                                                                                                                                                                                                       | buyer request authorized by the orchestrator                                                          |
| `Initiated` | `Cancelled` | buyer cancels before hold                                                                                                                                                                         | Yes            | set `outcome` to `Cancelled`                                                                                                                                                                                                                                                                                                                                     | buyer identified                                                                                      |
| `Initiated` | `Expired`   | `height >= initiated_deadline_height` with no hold created                                                                                                                                        | Yes            | set `outcome` to `Expired` and `resolved_at_unix`; no value moves and no lock is held                                                                                                                                                                                                                                                                            | n/a (deterministic trigger)                                                                           |
| `Reserved`  | `Executing` | seller begins work at `height < hold_deadline_height`                                                                                                                                             | Yes            | record `executing_height` and `execution_deadline_height`                                                                                                                                                                                                                                                                                                        | seller identified                                                                                     |
| `Reserved`  | `Cancelled` | buyer cancels at `height < hold_deadline_height`                                                                                                                                                  | Yes            | release hold; release this purchase's stake lock; set `outcome` to `Cancelled`                                                                                                                                                                                                                                                                                   | buyer identified                                                                                      |
| `Reserved`  | `Expired`   | `height >= hold_deadline_height` with no execution begun                                                                                                                                          | Yes            | release hold; release this purchase's stake lock; set `outcome` to `Expired` and `resolved_at_unix`                                                                                                                                                                                                                                                              | n/a (deterministic trigger)                                                                           |
| `Executing` | `Expired`   | `height >= execution_deadline_height` with no dispute filed                                                                                                                                       | Yes            | release hold; release this purchase's stake lock; set `outcome` to `Expired` and `resolved_at_unix`                                                                                                                                                                                                                                                              | n/a (deterministic trigger)                                                                           |
| `Executing` | `Frozen`    | buyer files a dispute at `height < execution_deadline_height` with an admissible `reason_class`                                                                                                   | Yes            | record `disputed_height`; dispute `Filed`; `evidence_close_height` = max(filed close, `execution_deadline_height`); record `authority_unavailable_height`; no transfer applied                                                                                                                                                                                   | buyer identified (else `UnauthorizedActor`); admissible `reason_class` (else `ReasonClassNotAllowed`) |
| `Executing` | `Settled`   | receipt verified at `height < execution_deadline_height`; checks 1–2 pass                                                                                                                         | Yes            | one transaction re-checks checks 1–2 and attaches `settlement_ref` under the non-null unique constraint; record `settled_height` and `audit_close_height`; receipt attached, not yet consumed; a `settlement_ref` already in the replay index, attached to another purchase, or lost to a concurrent attachment is refused `ReplayDetected` with no state change | seller identified                                                                                     |
| `Settled`   | `Auditable` | audit window opens                                                                                                                                                                                | Yes            | window opens at `settled_height`                                                                                                                                                                                                                                                                                                                                 | n/a                                                                                                   |
| `Settled`   | `Released`  | `audit_window_secs` is zero; deterministic close                                                                                                                                                  | Yes            | apply release transfer; outcome `Completed`; record `released_height = settled_height`, `correction_close_height` and `resolved_at_unix`; release this purchase's stake lock                                                                                                                                                                                     | n/a (deterministic trigger)                                                                           |
| `Auditable` | `Released`  | `height >= audit_close_height`; deterministic close takes precedence at the boundary                                                                                                              | Yes            | apply release transfer; outcome `Completed`; record `released_height = audit_close_height`, `correction_close_height` and `resolved_at_unix`; release this purchase's stake lock                                                                                                                                                                                 | n/a (deterministic trigger)                                                                           |
| `Auditable` | `Frozen`    | buyer files dispute at `height < audit_close_height` with an admissible `reason_class`                                                                                                            | Yes            | record `disputed_height`; dispute `Filed`; record `authority_unavailable_height`; no transfer applied                                                                                                                                                                                                                                                            | buyer identified (else `UnauthorizedActor`); admissible `reason_class` (else `ReasonClassNotAllowed`) |
| `Frozen`    | `Released`  | active authority resolves after the evidence window; `resolution.resolved_height == height`                                                                                                       | Yes            | apply outcome effects in one atomic transaction; record `resolved_height`, `released_height = resolved_height`, `correction_close_height`, `resolved_at_unix`; release this purchase's stake lock                                                                                                                                                                | active authority matched to the purchase `AuthorityRef`                                               |

A caller holding none of the listed roles for a transition is refused with
`UnauthorizedActor`. The `Side Effects` column names the intended reservation
effect; while check 5 is closed no reservation transition executes
(§Settlement Preconditions check 5), and no reservation transition appends a
`TransferApplied` event.

Dispute filing evaluates duplicate-dispute membership before the state
trigger: if the purchase record already has a `Dispute` (open or resolved), a
new filing is refused `DuplicateDispute`, while a repeat that derives the same
`dispute_id` returns the existing dispute idempotently; only a purchase with no
existing dispute in `Executing` or `Auditable` proceeds to the state trigger
(any other state is refused `TransitionNotAllowed`).

Dispute lifecycle, separate from the purchase state:

```mermaid
stateDiagram-v2
  [*] --> Filed: buyer files from Auditable or Executing
  Filed --> Investigating: evidence window opens at filed_height
  Investigating --> Resolved: authority rules at or after evidence_close_height
```

| From            | To              | Trigger                                                                                                                                                              | Deterministic? | Side Effects                                                                                                                                                                                                                            | Signing Requirement                                                                                   |
| --------------- | --------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| (new)           | `Filed`         | buyer files from `Auditable` inside the audit window or from `Executing` before the execution deadline; `reason_class` admissible for the active `AuthorityRef.kind` | Yes            | record `dispute_id`, `reason_class`, `evidence_hash`, `filed_height`, `evidence_window_secs`, `evidence_close_height` and `authority_unavailable_height`; an inadmissible class is refused `ReasonClassNotAllowed` with no state change | buyer identified (else `UnauthorizedActor`); admissible `reason_class` (else `ReasonClassNotAllowed`) |
| `Filed`         | `Investigating` | evidence window opens at `filed_height`                                                                                                                              | Yes            | start the evidence clock                                                                                                                                                                                                                | n/a                                                                                                   |
| `Investigating` | `Resolved`      | `height >= evidence_close_height`; authority rules                                                                                                                   | Yes            | record `Resolution` with `resolved_height`                                                                                                                                                                                              | active authority matched to the purchase `AuthorityRef`                                               |

#### Liveness, Recovery and Time Bounds

- **Liveness check:** no heartbeat. Liveness is the recorded deterministic
  deadline for `Reserved` and `Executing` and the deterministic close of the
  audit, evidence and correction windows; an aged hold or a `Frozen` purchase
  is an alert, not an automatic release.
- **Recovery semantics:** on restart the orchestrator reconstructs state from
  persisted `Purchase`, `Dispute`, reservation and `transfer_events` records. A
  `Frozen` purchase with no reachable authority stays `Frozen` and observable;
  it is never auto-released.
- **Time bounds:** the initiation deadline is recorded at creation, the hold deadline is recorded at hold creation, the
  execution deadline when execution begins, the audit close when settlement is
  recorded, the evidence close and the authority-unavailable height when the
  dispute is filed, and the correction close when a release is applied. All
  are heights per §Data Structures and close on the deterministic trigger in
  §Determinism Requirements.

A resolution MUST NOT be applied while the dispute is `Filed`. It takes effect
only from `Investigating` after the evidence window has closed on the
deterministic trigger in §Determinism Requirements; there is no authority
override of the close trigger. A resolution attempted while the dispute is
`Filed` or while `height < evidence_close_height` is refused with
`WindowNotClosed`; a resolution whose `resolved_height` differs from the
applying height is refused `TransitionNotAllowed`. This makes the investigation
stage a real timed state instead of conflating it with `Filed`.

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
components, conservation, the active-authority match (including the
stored-kind versus configured-kind recheck), vault ownership, vault asset and chain,
§Settlement Preconditions (checks 5 and 6 included), for a purchase with a
settlement receipt that the persistent replay index does not already contain
`settlement_ref` (`ReplayDetected`), and, for `Valid`, that the seller's locked
chain-scoped stake row exists on `purchase.chain_id`. If any validation fails, no hold release, refund, transfer, slash,
receipt consumption, replay-index entry, outcome change or audit row is written;
the purchase remains `Frozen` and the typed error is returned. On success the
hold release or refund, `TransferApplied` (when applicable), slash (for `Valid`),
receipt consumption, replay-index entry, outcome and resolved fields commit
together. A refused resolution therefore leaves the receipt unconsumed and the
purchase `Frozen`, never half-applied.

Every terminal resolution of a purchase that has a settlement receipt refuses
`ReplayDetected` if the persistent replay index already holds `settlement_ref`;
otherwise it consumes that receipt and records `settlement_ref` exactly once in
the persistent replay index, whether or not it appends a `TransferApplied`
event. A `Valid` resolution therefore consumes the receipt even though it
appends no transfer.

#### Pre-settlement disputes

A dispute filed from `Executing` occurs before `Executing → Settled`; the
purchase has `settlement_ref = None` and no settlement receipt exists. The
dispute resolves from `Frozen → Released` under the same outcome table with the
receipt step omitted:

- `Valid`: release the hold back to the buyer without a `TransferApplied`; no
  settlement receipt exists, so none is consumed and no replay-index entry is
  written; append the chain-scoped slash; outcome `Refunded`.
- `Invalid`: append one `TransferApplied` from the buyer vault to the seller
  vault for `amount_micro_octo_w` with `settlement_ref = None`, authorized by
  the recorded `Resolution`, and record its 32-byte `event_id` in
  `purchase.applied_event_ids` in the same transaction; outcome
  `CompletedAfterDispute`.
- `Partial`: append one `TransferApplied` for `seller_amount_micro_octo_w` with
  `settlement_ref = None`, record its 32-byte `event_id` in
  `purchase.applied_event_ids` in the same transaction, release the remainder,
  and record no replay-index entry; outcome `PartiallyRefunded`.

Idempotence for these effects is bounded by the unique `dispute_id` and the
`Frozen → Released` transition; a second resolution is refused
`TransitionNotAllowed`.

After `Released`, the outcome is immutable. A correction for an error in an
applied transfer uses the RFC-0960 `TransferCorrected` event, is authorized only
inside the correction window by a valid `GovernanceActionProof`, and never
rewrites the outcome. `TransferCorrected` references an applied transfer by
`(chain_id, original_event_id)`, where `original_event_id` is the 32-byte
`transfer_events.event_id` (§Data Structures); the referenced event MUST be an
element of `purchase.applied_event_ids`, and the correction's `purchase_id`,
`settlement_ref`, `from_vault_id`, `to_vault_id` and `amount_micro_octo_w` MUST
equal that original `TransferApplied` event. A correction voids the original
transfer for the balance projection (the referenced debit and credit are
excluded, restoring the pre-transfer balances when the current balances cover
the removal) while the original event stays in the log. If excluding the
original credit would drive the credited `to_vault`'s event-log projection
negative (RFC-0960-v37 `ProjectionError::BalanceUnderflow`) or make its
available balance (§Balance, the corrected event-log projection minus active
holds) negative, the correction is refused `InsufficientBalance` with no
`TransferCorrected` appended; released seller funds
are not locked during the correction window, so a wrong release whose credited
funds were already spent is not correctable and is recorded as a residual risk
in §Adversarial Review. A `Valid` resolution appends no transfer and therefore
has no correction event under this path, and a wrong `Valid` refund or slash is
recorded as a residual risk in §Adversarial Review rather than claimed
correctable.

### §Algorithms

#### Purchase creation

1. Require an authenticated caller DID equal to `buyer` (otherwise
   `UnauthorizedActor`; caller authentication per §Lifecycle Requirements and
   IA-11).
2. Validate the purchase inputs: buyer and seller DIDs parse (otherwise
   `PartyInvalid`), amount is scale-0, positive and within the resolved policy
   cap (`AmountInvalid`), policy windows, `block_interval_secs` and
   `governance_snapshot_max_age_blocks` are valid and the duration quotients
   and `initiated_deadline_height` sum are representable (`PolicyInvalid`,
   §Data Structures), authority is present and resolves to an `AuthorityKind`
   which is stored on `AuthorityRef.kind` (`AuthorityMissing`), the buyer
   vault, seller vault and chain exist, the buyer vault is owned by `buyer` and
   the seller vault by `seller` (the RFC-0960 vault key is `(chain_id,
owner_did, asset_id)`), both vaults belong to `chain_id` and carry the same
   `asset_id` equal to the OCTO-W asset id derived per RFC-0105 §Asset ID
   Derivation (`VaultOrChainInvalid`), and the buyer's capability root hash is
   recorded (`buyer_cap_root_hash`).
3. Derive `purchase_id` per §Data Structures and `invocation_hash` from it;
   refuse with `DuplicatePurchase` when any purchase record (active or terminal,
   including an `Initiated` record) already carries the same `purchase_id`. The
   same `purchase_id` is never reused after a terminal purchase; a new purchase
   of the listing requires a new `purchase_nonce`.
4. In one transaction create the `Initiated` record with the fields listed in
   §Data Structures, including the captured window parameters,
   `amount_cap_micro_octo_w = resolved policy cap` and
   `initiated_deadline_height = created_height + ceil_div(hold_window_secs,
block_interval_secs)`.

#### Hold creation

1. Require the existing `Initiated` record for this call, confirm its stored
   `purchase_id` equals the §Data Structures derivation and that no other
   purchase record carries the same `purchase_id` (`DuplicatePurchase`),
   re-validate the stored static fields against Purchase creation steps 2–3
   using the stored window parameters and stored `amount_cap_micro_octo_w`
   (never the policy in force at this height; a stored value that no longer
   validates is refused with the same typed error), and check hold-time state:
   validate that `height + ceil_div(hold_window_secs, block_interval_secs)`
   fits in `u64` for the `hold_deadline_height` this transition records and
   that `height` is recorded as `reserved_height` (`PolicyInvalid` before any
   state change), the seller has a chain-scoped stake row
   on `chain_id` with `stake_micro_octo_w > 0` and
   `initial_stake_micro_octo_w > 0` that is not permanently banned
   (`SellerStakeMissing`, `SellerStakeInvalid`, `SellerBanned`), and the
   buyer's available balance per RFC-0960 §2.5 is at least
   `amount_micro_octo_w` (`InsufficientBalance`).
2. Require §Settlement Preconditions checks 3–6 to pass; checks 1–2 do not
   apply because no settlement receipt exists at hold time. While check 5 is
   closed or check 6 is unenforced (`SettlementPreconditionFailed`) no state is
   written.
3. In one transaction: create an active reservation against the buyer vault
   for `amount_micro_octo_w` and record its reservation state transition event
   (`ReservationUpdated` in RFC-0960 §4), acquire the seller's chain-scoped
   stake lock for this purchase, set `reservation_id = Some(...)`, record
   `reserved_height` and `hold_deadline_height`, and move the purchase to
   `Reserved` with `reserved_at_unix`. The reservation is the hold; hold
   creation appends no `TransferApplied` event and moves no value, and the
   event's storage is governed by §Settlement Preconditions checks 4 and 5.

#### Release

Refusal precedence in this algorithm is: when `settlement_ref` is present and
the persistent replay index already holds it, refuse `ReplayDetected` before
any state or height check, so a repeated release or a release after a `Valid`
dispute that consumed the receipt is refused `ReplayDetected`; then evaluate
the state and height checks (`TransitionNotAllowed` / `WindowNotClosed`); then
the receipt, vault, chain and settlement precondition checks.

1. For a clean release, require either `Settled` with `audit_window_secs == 0`,
   or `Auditable` with `height >= audit_close_height`; a clean release from
   `Auditable` below `audit_close_height` or from `Settled` with a non-zero
   `audit_window_secs` is refused `TransitionNotAllowed` and writes nothing.
   For a post-dispute release, require `Frozen` with a recorded `Resolution`
   whose outcome is `Invalid`, `resolution.resolved_height == height`, and
   `height >= evidence_close_height` (a resolution below `evidence_close_height`
   is refused `WindowNotClosed`; a `resolved_height` differing from `height` is
   refused `TransitionNotAllowed`). Then require a verified receipt bound to
   the purchase by §Settlement Preconditions check 1 (including recomputed
   `receipt_id`, `router_signature` verification under `purchase.seller`, the
   cost-binding RFC-0959 settlement hash, and the separate RFC-0959 v2.0
   `SettlementEnvelope` `cost`/`cost_vault_id`/`chain_id` match), and
   for a post-dispute release that the resolution matches the active
   `AuthorityRef` (`AuthorityMismatch` for an id/version/kind mismatch). For a
   pre-settlement `Invalid` resolution (`settlement_ref = None`), require only
   the recorded `Resolution` and active authority match and omit the receipt
   check.
2. Refuse if the persistent replay index already contains the `settlement_ref`
   (when present), or if the buyer or seller vault row does not exist, its
   owner differs from the recorded party (`buyer` or `seller` respectively), its
   chain does not equal `purchase.chain_id`, or the two vaults' `asset_id`
   differs or is not the OCTO-W asset id derived per RFC-0105 §Asset ID
   Derivation. Require §Settlement
   Preconditions checks 1–6 to pass (checks 1–2 only when a settlement receipt
   exists).
3. Append exactly one `TransferApplied` event from the buyer vault to the
   seller vault for `amount_micro_octo_w`, with `settlement_ref` (which is
   `None` for a pre-settlement `Invalid` resolution), and record its 32-byte
   `event_id` in `purchase.applied_event_ids`.
4. When a settlement receipt exists, record `settlement_ref` in the persistent
   replay index and mark the receipt consumed; mark the reservation `Released`;
   record `released_height` as the deterministic close height — `settled_height`
   for the zero-window `Settled → Released` release, `audit_close_height` for
   the `Auditable → Released` release, or `resolution.resolved_height` for a
   `Frozen → Released` release — validate `correction_close_height =
released_height + ceil_div(correction_window_secs, block_interval_secs)`
   against `u64` (`PolicyInvalid` before any state change), and record
   `correction_close_height` and `resolved_at_unix`; set `outcome` to
   `Completed` for a clean release or `CompletedAfterDispute` after an
   `Invalid` dispute; release this purchase's stake lock (the row lock is
   released only when no lock-holding purchase for that seller on `chain_id`
   remains). Recording the deterministic close height, not the height at which
   a later node observes the release, makes `released_height` and therefore
   `correction_close_height` identical on every node. Steps 3 and 4 commit atomically so a transfer cannot be
   replayed or duplicated, and the `applied_event_ids` entry commits with the
   append.

#### Refund and partial split

Every outcome is one atomic transaction validated per §Lifecycle Requirements
`Atomicity`: validate the outcome, split components (scale-0, strictly
positive, bounded), conservation, active authority, preconditions, replay-index
membership (when a settlement receipt exists; refusal `ReplayDetected`), and —
for `Valid` — the seller's stake row before any write; a refusal writes nothing
and leaves the purchase `Frozen`.

- `Valid`: release the active hold without a `TransferApplied`; when a
  settlement receipt exists, record `settlement_ref` in the persistent replay
  index and mark the receipt consumed; append the chain-scoped slash event to
  the seller stake ledger; set `outcome` to `Refunded`.
- `Invalid`: apply the release path; set `outcome` to `CompletedAfterDispute`.
- `Partial`: append one `TransferApplied` for
  `seller_amount_micro_octo_w` with `settlement_ref` (which is `None` for a
  pre-settlement dispute), record its 32-byte `event_id` in
  `purchase.applied_event_ids`; when a settlement receipt exists, record
  `settlement_ref` in the persistent replay index and mark the receipt
  consumed; release the remainder of the hold; set `outcome` to
  `PartiallyRefunded`.
- When the purchase has a settlement receipt, `Valid`, `Invalid` and `Partial`
  each consume it and enter `settlement_ref` in the persistent replay index
  exactly once; receipt consumption is not conditional on a `TransferApplied`
  being appended. A pre-settlement dispute has no receipt and follows
  §Pre-settlement disputes.
- Neither path writes a second transfer for the refunded part.
- Every terminal resolution releases this purchase's stake lock; the row lock
  is released only when no lock-holding purchase for that seller on `chain_id`
  remains.

#### Authority replacement

1. Require a `Frozen` purchase with an open dispute, `height >=
authority_unavailable_height` (§Data Structures), and `replaced_at_height ==
height`; otherwise the replacement is refused with `TransitionNotAllowed` and
   writes nothing.
2. Recompute `authority_replacement_digest` as specified in §Authority, then
   verify `proof` as a `GovernanceActionProof`: exactly `GOVERNANCE_QUORUM = 3` distinct
   `GovernanceSigner`s sorted ascending by `pubkey`, each active at `snapshot`
   via `GovernanceRegistry::lookup_at_snapshot`, each signature valid over the
   recomputed digest through `verify_governance_signature`, and the
   `AuthorityReplacement` field `governance_set_hash` equal to
   `proof.governance_set_hash` and to
   `GovernanceRegistry::active_set_digest(snapshot)`. A stale or future
   snapshot on a chain-backed action (`proof.snapshot.block_height > height` or
   `height - proof.snapshot.block_height > governance_snapshot_max_age_blocks`)
   is refused `GovernanceSnapshotStale`; an off-chain MVE action whose `height`
   is its recorded ledger sequence has no chain block height to compare and is
   refused `GovernanceSnapshotStale` without comparing the sequence with
   `snapshot.block_height`; any other proof failure is refused
   `GovernanceProofInvalid`; both write nothing.
3. Require `previous == active AuthorityRef`, `replacement != previous`,
   that the active authority has not already resolved the dispute, and that
   `replacement` resolves at `(replacement.authority_id,
replacement.policy_version)` to a configured authority whose kind equals
   `replacement.kind`; a `previous` mismatch or a configured kind mismatch is
   refused `AuthorityMismatch`, an unresolvable replacement authority is refused
   `AuthorityMissing`, and a no-op replacement or an already-resolved dispute is
   refused `TransitionNotAllowed`, all writing nothing.
4. Append an `AuthorityReplacement` entry to `authority_history` in one
   transaction with the `AuthorityReplacement` audit event; the last
   `replacement` becomes the active `AuthorityRef` for subsequent resolutions.

#### Correction

1. Require the referenced purchase to be in state `Released` (otherwise
   `TransitionNotAllowed`); a purchase that is not `Released` records neither
   `released_height` nor `correction_close_height`, so the window bounds are not
   evaluated against missing fields. Then require `height >= released_height`,
   `height <= correction_close_height`,
   `corrected_at_height == height`, no existing `TransferCorrected` for the
   `(chain_id, original_event_id)` pair, and a valid `GovernanceActionProof` over
   `transfer_correction_digest` per §Authority, with the same quorum,
   active-set, signature and height-freshness rules as authority replacement;
   the proof's `governance_set_hash` MUST equal
   `GovernanceRegistry::active_set_digest(proof.snapshot)`. Require the
   referenced `original_event_id` (a 32-byte `transfer_events.event_id`) to be an
   element of the referenced `purchase_id`'s `applied_event_ids` and to identify
   a `TransferApplied` event of `chain_id` whose `settlement_ref`,
   `from_vault_id`, `to_vault_id` and `amount_micro_octo_w` equal the
   `TransferCorrection` fields; require that excluding that original transfer
   does not drive the credited `to_vault`'s event-log projection negative
   (RFC-0960-v37 `ProjectionError::BalanceUnderflow`) and does not make that
   vault's available balance (§Balance) negative. A correction outside the
   window is refused `CorrectionWindowClosed`; a correction that would underflow
   the credited vault's event-log projection or drive its available balance
   negative is refused `InsufficientBalance` with no
   `TransferCorrected` appended; a correction whose `corrected_at_height` differs
   from `height`, whose `original_event_id` is not in the referenced purchase's
   `applied_event_ids`, references a non-`TransferApplied` event, or names fields
   that differ from the original event is refused `TransitionNotAllowed`; a
   repeat correction for the same `(chain_id, original_event_id)` is refused
   `ReplayDetected`; a concurrent second correction loses the
   `transfer_corrections` primary key `(chain_id, original_event_id)` and is
   refused `ReplayDetected` with no `TransferCorrected` appended; a stale or
   future snapshot on a chain-backed action, or an off-chain MVE action with no
   chain block height, is refused `GovernanceSnapshotStale` under the
   authority-replacement height-domain rule; any other invalid
   proof is refused `GovernanceProofInvalid`. §Settlement Preconditions
   check 4 (the correction-row exclusion and correction-uniqueness gate) MUST
   pass, otherwise the correction is refused `SettlementPreconditionFailed`.
2. In one transaction, re-check that no row exists in `transfer_corrections`
   for `(chain_id, original_event_id)`, insert
   `(chain_id, original_event_id, correction_event_id)` into that table, and
   append the RFC-0960 `TransferCorrected` event referencing the original
   transfer event (`corrections = canonical_ser([original_event_id])` per
   RFC-0960-v37) with the matching `TransferCorrection` fields. The companion
   table `transfer_corrections` is created by
   `crates/octo-vault/migrations/v016__create_transfer_corrections.sql` with
   `chain_id BLOB(32) NOT NULL`, `original_event_id BLOB(32) NOT NULL`,
   `correction_event_id BLOB(32) NOT NULL` and
   `PRIMARY KEY (chain_id, original_event_id)`, because the landed `v014`
   `transfer_events` schema has no `original_event_id` column (its
   `corrections` column is a `BLOB` with no indexable element); a concurrent
   second correction fails that primary key, and the atomic insert plus append
   leaves no `transfer_corrections` row and no `TransferCorrected` event
   behind on refusal. The correction
   voids the original transfer: the RFC-0960-v37 correction fold excludes the
   referenced `TransferApplied`'s debit and credit from the balance projection,
   restoring the pre-transfer balances when the current balances cover the
   removal, and records the `TransferCorrected` event. The `TransferCorrected`
   row itself contributes nothing to either vault's event-log projection: the
   fold excludes every row with non-null `corrections` from the SUM in addition
   to the event each `corrections` element names, even though the correction row
   copies the original transfer's `from_vault_id`, `to_vault_id` and amount. A
   fold that counted the correction row would net the correction twice and is
   not the balance projection of this RFC. The original event stays in the log,
   no new `TransferApplied` is appended, supply is conserved, and the terminal
   outcome is never rewritten. A pre-settlement `Invalid` transfer has
   `settlement_ref = None`, so its correction carries `settlement_ref = None`
   and encodes the Option `None` byte in `transfer_correction_digest`.

#### Balance

The canonical balance formula is RFC-0960 §2.5:

```text
Balance = SUM(in) - SUM(out) - SUM(active escrow holds)
```

Two terms are distinguished. The **event-log projection** is
`SUM(in) - SUM(out)` over the RFC-0960-v37 §2.2 projection, scoped in §1.5
(which excludes the escrow term) and amended by this RFC: the SUM operands
exclude every row with non-null `corrections` and every event named in a
`corrections` element. A `TransferCorrected` row copies the original transfer's
`from_vault_id`, `to_vault_id` and amount, so the RFC-0960-v37
`sum_to_vault`/`sum_from_vault` predicates (vault match and `!= ZERO_VAULT_ID`
only) would otherwise count it and net the correction twice; the correction row
contributes nothing and the corrected event's debit and credit are removed.
This exclusion is a required amendment to RFC-0960-v37 §2.2 because the v37
predicates as written do not carry it; §Settlement Preconditions check 4 makes
it a reconciliation gate, and until the projector implements the exclusion a
correction is refused `SettlementPreconditionFailed` (TV-0986-38). The **available balance** is the formula above: the
event-log projection minus active holds on the vault. A hold is created only
when the buyer's available balance is at least `amount_micro_octo_w`; a
reservation or transfer that would make the available balance negative is
refused. A correction whose RFC-0960-v37 correction fold (excluding the
corrected event's credit and every correction row) would make the credited
`to_vault`'s event-log projection underflow (`ProjectionError::BalanceUnderflow`)
or would make that vault's available balance negative is refused
`InsufficientBalance` before any `TransferCorrected` is appended; both checks
are required because RFC-0960-v37 §1.5 excludes active holds. The projection
cache is a cache. Only the event-log projector updates it; no marketplace or
orchestrator path updates the cache directly.

### §Settlement Preconditions

No value moves until all of the following hold. Each is a fail-closed check
with a typed refusal; a failure produces no release, no refund, no slash and no
audit row.

1. **Settlement receipt bound to the purchase and to cost.** The marketplace
   settlement receipt is the RFC-0959 §Data Structures `SettlementReceipt`
   shape — `SettlementReceipt { envelope: SettlementReceiptEnvelope,
router_signature }` with `SettlementReceiptEnvelope { receipt_id,
event: SettlementEvent, nonce: [u8; 16], settled_at_unix }` and
   `event.cost: Dqa` (the project-wide cost carrier per RFC-0105 and
   RFC-0959-v2.8; the base RFC-0959 §Data Structures text still writes
   `MicroOCTO_W`, which is superseded and left unedited as Drift) — and
   `envelope.receipt_id` is this RFC's 32-byte `settlement_ref`
   (`SettlementReceiptId`). Those receipt types are RFC-0959 specification
   types; there is no landed `octo-core::settlement` module today (pricing and
   settlement moved to `quota-router-storage` on 2026-07-21). The vault and
   chain fields are not on this receipt: RFC-0959 v2.0 adds
   `cost_vault_id: Option<[u8; 32]>` and `chain_id: Option<[u8; 32]>` to the
   separate storage record `quota-router-storage::ask::SettlementEnvelope`
   (`settlement_hash`, `asker_did`, `holder_did`, `model`, `axes_consumed`,
   `ask_id`, `nonce: [u8; 32]`, `timestamp_unix`, `cost: Dqa`, `cost_vault_id`,
   `chain_id`; it carries no signature). No single envelope carries both
   `receipt_id`/`router_signature` and `cost_vault_id`/`chain_id`; both records
   MUST be verified for the same ask and cost. The landed
   `quota-router-storage::ask::SettlementReceipt` is `{ event, router_signature:
Vec<u8>, nonce: [u8; 16] }` with no `receipt_id` or envelope, and
   `verify_settlement_receipt` verifies the signature over
   `serde_json(event) || nonce || settled_at_unix` and recomputes
   `compute_settlement_hash(event)`, whose preimage omits `cost` (mission
   `settlement-hash-does-not-bind-the-cost`); the landed shape therefore
   satisfies neither the `receipt_id` recomputation nor the cost-binding
   requirement, and a receipt in that shape is refused
   `SettlementPreconditionFailed` until Phase 1 lands the envelope/receipt
   shape and the cost-binding preimage. RFC-0959-v2.8 defines a separate
   greenfield `quota-router-sm-engine::settlement_event::SettlementEvent`
   (`settlement_id`, `ask_id`, `cost_vault_id: VaultId`, `cost_asset_id`,
   `asset_kind`, `cost: Dqa`, `evidence_ref`, `ledger_height`,
   `governance_signature`, `nonce`) that has no `receipt_id`,
   `router_signature`, `cap_root_hash` or `invocation_hash` and whose
   `compute_settlement_body_hash` binds neither `cap_root_hash` nor
   `invocation_hash`; that type is not a marketplace settlement receipt and
   does not satisfy this check. For a settlement receipt attached to a
   purchase, verification MUST:
   - recompute `receipt_id = BLAKE3(canonical_ser((event, nonce,
settled_at_unix)))` and require it to equal `envelope.receipt_id` and the
     attached `purchase.settlement_ref`;
   - verify `router_signature` over `canonical_ser(envelope)` with
     `IdentityKey::verify` under `router_did = purchase.seller` (the serving
     node identity recorded on the purchase);
   - require `event.ask_id == purchase.listing_ref`, `event.cost ==
purchase.amount_micro_octo_w` (`Dqa` scale 0 on both sides, compared by value
     and scale; the base RFC-0959 `MicroOCTO_W` field is superseded),
     `event.cap_root_hash == purchase.buyer_cap_root_hash`, and
     `event.invocation_hash == purchase.invocation_hash`; matching
     `invocation_hash` binds the receipt to this purchase instance. The
     RFC-0959 §Settlement hash preimage includes the settled cost, the
     capability root hash, the ask id, the invocation hash and the axes, so a
     cost-binding settlement hash commits the signed event cost to the receipt;
     the landed `compute_settlement_hash(event)` omits `cost`, so until mission
     `settlement-hash-does-not-bind-the-cost` lands and the preimage binds cost
     a receipt verified only through a cost-omitting hash is refused
     `SettlementPreconditionFailed`;
   - verify the separate RFC-0959 v2.0 storage `SettlementEnvelope` for the
     same `ask_id` and cost: require its `cost == purchase.amount_micro_octo_w`,
     `cost_vault_id == Some(purchase.buyer_vault_id)` and `chain_id ==
Some(purchase.chain_id)`, and recompute its settlement hash over the
     v2.0/v2.1 preimage `model_wire || axes_consumed || ask_id || nonce ||
timestamp_unix || holder_did || Option cost_vault_id || Option chain_id`.
     The v2.0 vault/chain reject is not wired in the landed tree (mission
     `the-cross-chain-settlement-reject-is-never-called`), so check 1 performs
     the vault, chain and cost comparison itself. The storage
     `SettlementEnvelope::compute_settlement_hash` also omits `cost`, so the
     direct `cost` equality above is the binding check for that record until a
     cost-binding preimage lands.

   A mismatch, a missing or legacy `cost_vault_id` or `chain_id`, a hash that
   does not commit to cost, a tampered `receipt_id` or a failed receipt
   verification is refused `SettlementPreconditionFailed`. If the engine's
   RFC-0959-v2.8 `SettlementEvent` store is later made the source of
   marketplace receipts, an amendment MUST state the binding (for example a
   `settlement_binding_hash = BLAKE3("cipherocto/marketplace/settlement-binding/v1"
|| encode((purchase_id, buyer_cap_root_hash, invocation_hash)))` carried in
   `evidence_ref`) and add that binding to this check; this RFC does not claim
   the v2.8 body hash binds the purchase.

2. **Persistent replay rejection.** A settlement verdict requires a persistent
   replay index. If the store is unavailable or the CLI is not configured for
   persistence, the operation is refused rather than treated as fresh. A
   `settlement_ref` already present in the index or already attached to another
   purchase record (active or terminal) is refused `ReplayDetected`; a
   `settlement_ref` attaches to at most one purchase. `Executing → Settled`
   attachment is one transaction that re-checks this precondition and writes
   `purchase.settlement_ref`, and the purchase store enforces a uniqueness
   constraint on non-null `settlement_ref`; a concurrent or same-height second
   attachment therefore fails that constraint and is refused `ReplayDetected`
   with no state change (no `Settled` transition, hold or stake-lock effect).
3. **Vault and chain check wired.** The settlement path calls the vault/chain
   verifier; a missing vault, an owner differing from the recorded buyer or
   seller, a chain mismatch, or a vault `asset_id` mismatch or an asset id
   other than the OCTO-W asset id derived per RFC-0105 §Asset ID Derivation is
   refused `VaultOrChainInvalid`.
4. **Transfer-event discriminators enforced.** `transfer_events` carries the
   event-type discriminator, and the schema enforces at most one
   `TransferApplied` per non-null `settlement_ref` (`settlement_ref IS NOT
NULL`); `transfer_events.event_id` stays the v014 32-byte id (`BLOB(32)`, PK
   `(chain_id, event_id)`) per RFC-0960-v37, and `TransferCorrected.corrections`
   records that 32-byte id. Check 4 also requires the RFC-0960-v37 projection
   to carry this RFC's correction-row exclusion (rows with non-null `corrections`
   and events named in `corrections` excluded from both SUMs; §Balance); until
   the projector carries it, a correction is refused
   `SettlementPreconditionFailed`. Check 4 also requires the correction
   uniqueness constraint: the `transfer_corrections` companion table created by
   `crates/octo-vault/migrations/v016__create_transfer_corrections.sql` with
   primary key `(chain_id, original_event_id)` is written atomically with each
   `TransferCorrected` row (the v014 `corrections` `BLOB` has no indexable
   element); until that migration lands, a correction is refused
   `SettlementPreconditionFailed`. Without the discriminator and partial unique
   index, the one-release invariant is refused as unenforced.
5. **One reservation state machine and reconciliation with RFC-0014 and
   RFC-0960.** The landed `octo-settlement-core` enum, RFC-0014's
   `ReservationState` and RFC-0960 §2.3/§4 MUST be reconciled so one canonical
   machine governs reservation transitions, and reservations MUST be persisted
   with their state. The reconciliation MUST resolve at least: whether a
   dispute enters `Frozen` from `Auditable` (RFC-0014) or `Settled` (RFC-0960
   §4 coupling text) and whether an `Executing → Frozen` pre-settlement dispute
   edge exists; whether `Frozen` is terminal (RFC-0014) or proceeds
   through `Dispute` to `Rollback` or `Uphold` (RFC-0960 §4); whether the
   zero-window `Settled → Released` transition exists (RFC-0960 §4) or is
   omitted (RFC-0014's table); how reservation state transitions are recorded,
   since RFC-0960 §4 names `ReservationUpdated` events in `transfer_events`
   while the landed schema has no event-type discriminator; and receipt
   consumption on the dispute branch, where RFC-0960 §2.4/§4 leaves the receipt
   unconsumed on `Frozen → Dispute → Rollback` and this RFC supersedes that
   rule for marketplace purchases (I11). The reconciliation MUST also resolve
   the reservation-substrate `ReceiptId` carrier: RFC-0014 base text uses
   `[u8; 32]`, RFC-0014-v2 §S3 pins `ReceiptId(pub u64)`, and landed
   `octo-settlement-core` carries `u64`; this RFC's `settlement_ref`, replay
   index key and `transfer_correction_digest` field use RFC-0959's 32-byte
   `SettlementReceiptId`, and the reconciliation MUST state the canonical
   mapping between that id and the reservation-substrate carrier. The
   purchase-to-reservation mapping MUST also be stated as a table. **While
   check 5 is closed** — no reconciled canonical machine or receipt mapping
   exists — every operation whose side effect requires a reservation
   transition (hold creation `Initiated → Reserved`, `Reserved → Executing`,
   settlement attachment `Executing → Settled`, `Executing → Frozen` and
   `Auditable → Frozen` dispute filing, `Settled → Auditable`, hold release,
   hold refund and reservation `Released`) is refused with
   `SettlementPreconditionFailed` before any state change, and
   no reservation transition executes. Once the reconciliation lands, that
   mapping table is normative and a purchase or reservation transition the
   canonical machine does not permit is refused with `TransitionNotAllowed`. No
   reservation transition appends a `TransferApplied` event.
6. **Seller stake lock enforced.** While any purchase for a seller on
   `purchase.chain_id` is in a lock-holding state (`Reserved`, `Executing`,
   `Settled`, `Auditable` or `Frozen`), the seller's chain-scoped stake row is
   locked: the slashing substrate refuses any stake withdrawal or reduction
   that would release locked stake. Hold creation acquires a lock for that
   purchase atomically with the hold (`Initiated → Reserved`); an `Initiated`
   purchase holds no reservation and no stake lock and does not inhibit the
   row-lock release. A transition to `Cancelled`, `Expired` or `Released`
   releases that purchase's lock, and the row lock is released only when no
   lock-holding purchase for that seller on `chain_id` remains; a slash applies
   to the locked stake. If the lock is not enforced, hold creation is refused
   `SettlementPreconditionFailed` until it lands.
7. **Audit trail written after checks.** The settlement audit row is appended
   only after checks 1–6 pass, so the canonical record never records an
   unverified settlement.

The ordering is frozen: 1 binds what the record claims, 2 and 3 make the
verification real, 4 and 5 enforce the ledger invariants, 6 locks the seller
stake, and 7 records the result.

### §Ledger Invariants

| ID  | Invariant                                                                                                                                                                                                                                                                                                                                  |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| I1  | Held value exists only as a vault position plus an active reservation. No struct field is custody.                                                                                                                                                                                                                                         |
| I2  | At most one active hold exists per purchase, at most one purchase attaches a given `settlement_ref`, and at most one `TransferApplied` exists per non-null `settlement_ref`.                                                                                                                                                               |
| I3  | Every release, refund, partial split and slash is explained by events; the projection equals the log.                                                                                                                                                                                                                                      |
| I4  | Unknown authority, unknown chain, missing vault, invalid amount or unconfigured replay store refuses; silence never moves funds.                                                                                                                                                                                                           |
| I5  | History is append-only. Corrections are new `TransferCorrected` events referencing the corrected event; originals stay in the log, and the balance projection excludes a corrected transfer (voiding its debit and credit) and excludes every row with non-null `corrections`, including the `TransferCorrected` row itself, from the SUM. |
| I6  | No path other than the event-log projector updates the balance projection cache.                                                                                                                                                                                                                                                           |
| I7  | Every value-affecting transition is idempotent under its stable key (`purchase_id`, `settlement_ref`, `dispute_id`, and `(chain_id, original_event_id)` for a correction).                                                                                                                                                                 |
| I8  | Every value-affecting transition is authorized against the party and role recorded on the purchase.                                                                                                                                                                                                                                        |
| I9  | Amounts are scale-0, positive and policy-bounded before any hold is created.                                                                                                                                                                                                                                                               |
| I10 | A window close is decided by a deterministic trigger, not a node-local wall clock.                                                                                                                                                                                                                                                         |
| I11 | Every terminal resolution of a purchase that has a settlement receipt consumes it and records `settlement_ref` once in the replay index, including `Valid` with no `TransferApplied`; a pre-settlement dispute has no receipt and records none.                                                                                            |
| I12 | A hold is created only when the buyer's available balance (RFC-0960 §2.5) is at least `amount_micro_octo_w`; available balance never goes negative; a correction whose correction fold would make the credited vault's event-log projection or available balance negative is refused `InsufficientBalance`.                                |

### §Authority

- A purchase records an original `AuthorityRef` and an append-only
  `authority_history`. The active `AuthorityRef` is the last entry's
  `replacement`, or `authority` when the history is empty. A resolution MUST
  match the active authority: `resolution.authority_id ==
active.authority_id`, `resolution.policy_version ==
active.policy_version`, the configured authority at `(active.authority_id,
active.policy_version)` resolves to the same `AuthorityKind` as the stored
  `active.kind` (a stored/configured kind mismatch is refused
  `AuthorityMismatch`), and the active `AuthorityRef.kind` admits the dispute
  reason class (an inadmissible class is refused `ReasonClassNotAllowed`). A
  caller whose authenticated DID is not `active.authority_id` is refused
  `UnauthorizedActor` before the resolution record is evaluated; an
  `authority_id` or `policy_version` mismatch is refused `AuthorityMismatch`.
- RFC-0900 §Dispute Evidence Challenge classes map to authority kinds: an
  `Automatic` authority may resolve `Timeout`, `ProviderError`, `LatencyHigh`
  and `FailedResponse`; a `ManualOrGovernance` authority may resolve any class,
  including `GarbageResponse`. The kind is resolved from the configured
  authority at `(authority_id, policy_version)` and stored on `AuthorityRef`.
  At dispute filing, the buyer MUST validate `reason_class` against the stored
  active `AuthorityRef.kind`; an inadmissible class is refused
  `ReasonClassNotAllowed` with no state change. The same class admission is
  rechecked at resolution and an inadmissible resolution is refused
  `ReasonClassNotAllowed`.
- Governance authorization uses `GovernanceActionProof`: a signer set of
  exactly `GOVERNANCE_QUORUM = 3` distinct `GovernanceSigner`s sorted
  lexicographically ascending by `pubkey`, active at `snapshot`,
  `governance_algorithm_id` per RFC-0009, and `governance_set_hash` equal to
  `GovernanceRegistry::active_set_digest(snapshot)`; governance proposal and
  policy types are RFC-0013 `GovernanceProposal` / `GovernancePolicy`.
- The signed digests bind the action with domain separation and the exact §Data
  Structures element encodings; `AuthorityKind` is one byte (`Automatic = 0`,
  `ManualOrGovernance = 1`) and `record_type_tag` is one byte (`Purchase = 0`,
  `Dispute = 1`):
  - `authority_replacement_digest = BLAKE3("cipherocto/marketplace/authority-replacement/v1" || encode((purchase_id, dispute_id, chain_id, previous.authority_id, previous.policy_version, previous.kind, replacement.authority_id, replacement.policy_version, replacement.kind, governance_set_hash, replaced_at_height)))`
  - `transfer_correction_digest = BLAKE3("cipherocto/marketplace/transfer-correction/v1" || encode((purchase_id, chain_id, settlement_ref, original_event_id, from_vault_id, to_vault_id, amount_micro_octo_w, corrected_at_height, governance_set_hash)))`
  - `record_access_digest = BLAKE3("cipherocto/marketplace/record-access/v1" || encode((record_type_tag, record_id, purchase_id, chain_id, governance_set_hash)))`

  Element sources are pinned. In `authority_replacement_digest`, `purchase_id`
  is the `Frozen` purchase being replaced, `dispute_id` is the `dispute_id` of
  that purchase's open `Dispute` (the replacement requires a `Frozen` purchase
  with an open dispute, and a purchase has at most one open dispute), and
  `chain_id` is `purchase.chain_id`. In `transfer_correction_digest`,
  `purchase_id` is the purchase whose `applied_event_ids` contains
  `original_event_id`, and `chain_id` is `purchase.chain_id`. In
  `record_access_digest`, `record_id` is the `purchase_id` for a `Purchase` and
  the `dispute_id` for a `Dispute`, `purchase_id` is the purchase the record
  belongs to (identical to `record_id` for a purchase), and `chain_id` is that
  purchase's `chain_id`.

  Each signer signs the recomputed digest; verification calls
  `verify_governance_signature(governance_algorithm_id, signer.pubkey, digest,
signer.signature)` for each signer. A proof minted for another action, record
  or purchase fails because the digest is recomputed from this action. In every
  digest tuple the `governance_set_hash` element is `proof.governance_set_hash`,
  and verification requires that value to equal
  `GovernanceRegistry::active_set_digest(proof.snapshot)` (a mismatch is refused
  `GovernanceProofInvalid`). When the corrected transfer is a pre-settlement
  `Invalid` transfer, `settlement_ref` is `None` and the correction tuple
  encodes the RFC-0126 Option `0x00` byte.

- `GovernanceActionProof` snapshot freshness is height-based:
  `proof.snapshot.block_height <= height` and `height -
proof.snapshot.block_height <= governance_snapshot_max_age_blocks`, where
  `height` is the purchase/action height source; both sides are chain block
  heights (`GovernanceSnapshot.block_height` is a chain block height), so an
  off-chain MVE governance action whose `height` is the recorded ledger
  sequence has no chain block height to compare and is refused
  `GovernanceSnapshotStale` rather than comparing a sequence with a block
  height; a future or stale snapshot is refused `GovernanceSnapshotStale`.
  `finalized_at_unix` and `epoch` identify
  the snapshot but are not compared with a wall clock by this RFC; for
  marketplace governance actions this height rule supersedes RFC-0968's
  `now_unix` snapshot-freshness comparison, while
  `GovernanceRegistry::active_set_digest(snapshot)` and `lookup_at_snapshot`
  still apply.
- The recorded authority is **available** until `authority_unavailable_height`
  and **unavailable** at and after `authority_unavailable_height` when no
  `AuthorityReplacement` has been appended. Before that height, a caller whose
  authenticated DID is not the active `AuthorityRef.authority_id` is refused
  `UnauthorizedActor`; a `Resolution` record whose `authority_id` or
  `policy_version` differs from the active `AuthorityRef`, or whose
  stored/configured kind mismatch fails, is refused `AuthorityMismatch`. At or
  after it, a resolution attempted with no replacement appended is refused
  `AuthorityUnavailable`; the purchase stays `Frozen` and no automatic release,
  refund or slash occurs.
- Once unavailable, an authorized governance event may replace the authority
  for that purchase. The replacement event is `AuthorityReplacement` (embedded
  `GovernanceActionProof`, `previous`, `replacement`, `governance_set_hash`,
  `replaced_at_height`) and is authorized only at
  `height >= authority_unavailable_height` with `replaced_at_height == height`;
  its `previous` MUST equal the currently active `AuthorityRef`, its
  `replacement` MUST differ from `previous`, and the event's
  `governance_set_hash` MUST equal `proof.governance_set_hash`, and its
  `replacement` MUST resolve at `(replacement.authority_id,
replacement.policy_version)` to a configured authority whose kind equals
  `replacement.kind`; a `previous` mismatch or configured kind mismatch is
  refused `AuthorityMismatch`, an unresolvable replacement authority is refused
  `AuthorityMissing`, and a hash failure is refused `GovernanceProofInvalid`; a
  no-op replacement or a height mismatch is refused `TransitionNotAllowed`. An
  invalid proof is refused with `GovernanceProofInvalid`; a stale or future
  snapshot is refused `GovernanceSnapshotStale`.
- `Correct an applied transfer` is authorized only by a valid
  `GovernanceActionProof` over `transfer_correction_digest` on a purchase in
  state `Released` (a correction on any other purchase state is refused
  `TransitionNotAllowed` before any window comparison) inside the
  correction window `released_height <= height <= correction_close_height` with
  `corrected_at_height == height`, no existing `TransferCorrected` for the same
  `(chain_id, original_event_id)`, `original_event_id` a 32-byte
  `transfer_events.event_id` listed in the referenced purchase's
  `applied_event_ids`, and fields equal to the referenced original
  `TransferApplied` event; outside the window it is refused with
  `CorrectionWindowClosed`, a correction that would drive the credited vault's
  event-log projection or available balance negative is refused
  `InsufficientBalance` with no event appended, a height mismatch, a non-member or non-matching original event, or a non-`Released` purchase is
  refused `TransitionNotAllowed`, a repeat correction with `ReplayDetected`,
  and proof failures use `GovernanceProofInvalid` / `GovernanceSnapshotStale`.
- Read access by a governance signer is verified as a `GovernanceActionProof`
  over `record_access_digest`: the verifier recomputes `record_access_digest`
  for the `Purchase` or `Dispute` under access, requires `proof.signers` to be
  exactly `GOVERNANCE_QUORUM = 3` distinct `GovernanceSigner`s sorted ascending
  by `pubkey`, each active at `proof.snapshot` via
  `GovernanceRegistry::lookup_at_snapshot(signer.pubkey, &proof.snapshot)`,
  each signature valid over the recomputed `record_access_digest` via
  `verify_governance_signature(proof.governance_algorithm_id, signer.pubkey,
record_access_digest, signer.signature)`, and `proof.governance_set_hash` equal
  to `GovernanceRegistry::active_set_digest(proof.snapshot)`; any digest,
  quorum, active-set, signature or set-hash failure is refused
  `GovernanceProofInvalid`, and a snapshot failing the height-freshness rule at
  the access height is refused `GovernanceSnapshotStale`. The access path in
  §Privacy additionally requires the presenter challenge and the current
  active-set membership check.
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
    refused with `SellerBanned`. A `Valid` resolution against an already-banned
    seller applies the buyer refund and consumes the receipt but records no
    further slash, including a row whose stake is zero because prior slashes
    consumed it.
- The seller's chain-scoped stake row on `purchase.chain_id` is locked while
  any purchase for that seller on `chain_id` is in a lock-holding state
  (`Reserved`, `Executing`, `Settled`, `Auditable` or `Frozen`; §Settlement
  Preconditions check 6): the slashing substrate refuses any stake withdrawal
  while a lock is held, hold creation acquires a lock for that purchase at
  `Initiated → Reserved`, an `Initiated` purchase holds no lock and does not
  inhibit release, and `Cancelled`, `Expired` or `Released` releases that
  purchase's lock; the row lock is released only when no lock-holding purchase
  for that seller on `chain_id` remains. A slash applies to the
  locked stake before release. For a `Valid` resolution, a row that is absent
  at resolution is refused `SellerStakeMissing` atomically before any write; a
  zero-stake row at resolution is already banned because the lock prevents
  withdrawal, so its refund still proceeds as stated above.
- Hold creation requires the seller's chain-scoped stake row on
  `purchase.chain_id` with `stake_micro_octo_w > 0` and
  `initial_stake_micro_octo_w > 0`; absence is refused with
  `SellerStakeMissing` and a zero-stake row with `SellerStakeInvalid`. A
  `Valid` resolution re-reads the locked row; it applies the refund, consumes
  the receipt, and appends the slash unless the seller is already banned.
- A seller with no stake row or a zero-stake row is refused admission at hold
  creation rather than treated as an un-slashable participant.
- `Partial` components are strictly positive (`> 0`) and must sum to the held
  amount; a zero or non-positive component is refused with
  `SplitComponentInvalid` and a non-conserving split with
  `SplitDoesNotConserve`.
- Dispute bond or fee policy is a protocol parameter, not fixed by this RFC
  (§Open Questions). No false-dispute reputation signal is specified by this
  RFC; that remains an open question rather than a stated defense.

### §Determinism Requirements

| Requirement            | Mechanism                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ---------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Height source          | `height` is chain block height for chain-backed settlement or the recorded ledger sequence for the off-chain MVE; governance snapshot freshness compares chain block heights only and the off-chain MVE ledger sequence is never compared with `GovernanceSnapshot.block_height` (such an action is refused `GovernanceSnapshotStale`); `block_interval_secs > 0`; `ceil_div(a, b) = ((a as u128 + b as u128 - 1) / b as u128)` computed in `u128` and refused `PolicyInvalid` if the quotient or height sum exceeds `u64`, or if `hold_window_secs`, `execution_window_secs`, `evidence_window_secs`, `authority_unavailable_secs`, `block_interval_secs` or `governance_snapshot_max_age_blocks` is zero |
| Window close           | `audit_close_height = settled_height + ceil_div(audit_window_secs, block_interval_secs)`; recorded at `Settled`; at `height == audit_close_height` the close takes precedence and a dispute requires `height < audit_close_height`; two nodes holding identical records compare only heights                                                                                                                                                                                                                                                                                                                                                                                                               |
| Expiry                 | `initiated_deadline_height = created_height + ceil_div(hold_window_secs, block_interval_secs)`, `hold_deadline_height = reserved_height + ceil_div(hold_window_secs, block_interval_secs)` and `execution_deadline_height = executing_height + ceil_div(execution_window_secs, block_interval_secs)`; recorded at creation, hold creation and execution begin; `Initiated → Expired`, `Reserved → Expired` and `Executing → Expired` fire at `height >= deadline` and take precedence at the deadline; hold creation and cancel require `height < initiated_deadline_height` and begin/cancel require `height < hold_deadline_height` and settle/dispute require `height < execution_deadline_height`      |
| Evidence window        | `evidence_close_height = max(filed_height + ceil_div(evidence_window_secs, block_interval_secs), execution_deadline_height)` for a dispute filed from `Executing`, and `filed_height + ceil_div(evidence_window_secs, block_interval_secs)` from `Auditable`; recorded at filing; resolution refused below `evidence_close_height`                                                                                                                                                                                                                                                                                                                                                                         |
| Correction window      | `released_height` is `settled_height` for the zero-window release, `audit_close_height` for the audit close and `resolved_height` for a post-dispute release; `correction_close_height = released_height + ceil_div(correction_window_secs, block_interval_secs)`; recorded at release; corrections refused above it                                                                                                                                                                                                                                                                                                                                                                                       |
| Authority availability | `authority_unavailable_height = evidence_close_height + ceil_div(authority_unavailable_secs, block_interval_secs)`; stored on the `Dispute` at filing; governance replacement refused below it; governance action snapshot freshness is the height rule `snapshot.block_height <= height` and `height - snapshot.block_height <= governance_snapshot_max_age_blocks` (`GovernanceSnapshotStale`), comparing chain block heights only; an off-chain MVE action with no chain block height is refused `GovernanceSnapshotStale` and its ledger sequence is never compared with `snapshot.block_height`                                                                                                       |
| Wall-clock fields      | Observability only; never compared on a value-affecting branch. `GovernanceSnapshot.finalized_at_unix` and `epoch` identify the snapshot but are not compared with a wall clock; this supersedes RFC-0968's `now_unix` freshness comparison for marketplace actions (`GovernanceSnapshotStale` is height-based)                                                                                                                                                                                                                                                                                                                                                                                            |
| Canonical encoding     | RFC-0126 canonical serialization for every hashed preimage                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Amount arithmetic      | Scale-0 `Dqa` (RFC-0105) and the integer micro-percent slash formula above; no `f64` on the value path                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |

### §RFC-0008 Execution Class Mapping

| Operation                                                       | Class | Rationale                                                         |
| --------------------------------------------------------------- | ----- | ----------------------------------------------------------------- |
| `purchase_id` derivation, settlement hash, receipt id           | A     | Pure functions over canonical bytes                               |
| Hold creation, release, refund, partial split, slash arithmetic | A     | Consensus-relevant value transitions; identical inputs must agree |
| Window close decision                                           | A     | Deterministic height/sequence trigger                             |
| Observability timestamps                                        | B     | Wall clock recorded for telemetry, not a value condition          |

### §Error Handling

Refusals are typed and fail closed:

| Error                          | Trigger                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `AmountInvalid`                | `amount_micro_octo_w` has non-zero scale, is non-positive, or exceeds the policy cap captured as `amount_cap_micro_octo_w` at purchase creation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `AuthorityMissing`             | Purchase creation or authority replacement naming an unresolvable configured authority                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `AuthorityMismatch`            | A `Resolution` `authority_id` or `policy_version` differs from the active `AuthorityRef`, a stored `AuthorityRef.kind` differs from the configured authority resolution, an `AuthorityReplacement.previous` differs from the active `AuthorityRef`, or a replacement's configured kind differs from `replacement.kind`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `AuthorityUnavailable`         | A resolution is attempted at or after `authority_unavailable_height` while no `AuthorityReplacement` has been appended; the purchase stays `Frozen`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `CorrectionWindowClosed`       | A correction on a `Released` purchase is attempted at `height < released_height` or `height > correction_close_height`; a correction on a purchase in any other state is refused `TransitionNotAllowed`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `DuplicateDispute`             | A new dispute is filed for a purchase that already has a dispute; evaluated before the state trigger; a repeat with the same derived `dispute_id` returns the existing dispute instead                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `DuplicatePurchase`            | The derived `purchase_id` already exists on another purchase record, active or terminal, including an `Initiated` record; refused at `Initiated` creation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `GovernanceProofInvalid`       | A replacement, correction or record-access `GovernanceActionProof` fails digest, quorum, active-set, signature, `governance_set_hash` or current active-set verification                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `GovernanceSnapshotStale`      | An `AuthorityReplacement`, correction or record-access `snapshot.block_height` is greater than `height` or older than `governance_snapshot_max_age_blocks`, or an off-chain MVE governance action has no chain block height to compare (its `height` is a recorded ledger sequence and is never compared with `snapshot.block_height`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `PolicyInvalid`                | A duration quotient is not representable in `u64` at creation, an anchor height addition overflows `u64` at creation (`initiated_deadline_height`) or at the transition that records the deadline, or `hold_window_secs`, `execution_window_secs`, `evidence_window_secs`, `authority_unavailable_secs`, `block_interval_secs` or `governance_snapshot_max_age_blocks` is zero                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `InsufficientBalance`          | Buyer's available balance per RFC-0960 §2.5 is below `amount_micro_octo_w` at hold creation, or a correction's RFC-0960-v37 correction fold would make the credited `to_vault`'s event-log projection or available balance negative                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `PartyInvalid`                 | Buyer or seller DID fails canonical parse                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `ReasonClassNotAllowed`        | The dispute reason class is not admissible for the active `AuthorityRef.kind`, at dispute filing or resolution                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `ReplayDetected`               | The persistent replay index already holds the `settlement_ref`, another purchase record already attaches it, a concurrent attachment loses the non-null `settlement_ref` unique constraint, or a `TransferCorrected` already references the `(chain_id, original_event_id)` pair, including a concurrent second correction that loses the `transfer_corrections` primary key on `(chain_id, original_event_id)`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `SellerBanned`                 | Hold creation for a seller whose chain-scoped stake row has `cumulative_loss_pct_micro >= PERMANENT_BAN_AT_MICRO`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `SellerStakeMissing`           | The seller has no chain-scoped stake row at hold creation, or the row is absent for a required slash at resolution                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `SellerStakeInvalid`           | The seller chain-scoped stake row has zero `stake_micro_octo_w` or zero `initial_stake_micro_octo_w` at hold creation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `SettlementPreconditionFailed` | Any check in §Settlement Preconditions fails, including check 5 while the reconciliation is closed or check 6 while the seller stake lock is unenforced                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `SplitComponentInvalid`        | A `Partial` split component is negative, zero, non-scale-0, or exceeds the held amount                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `SplitDoesNotConserve`         | A `Partial` split does not sum to the held amount                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `TransitionNotAllowed`         | A purchase or dispute transition not listed in §Lifecycle Requirements, an `AuthorityReplacement` attempted on a non-`Frozen` purchase, without an open dispute, before `authority_unavailable_height`, by a no-op `replacement == previous`, with `replaced_at_height != height`, or after the active authority resolved the dispute, a correction on a purchase that is not `Released`, a correction with `corrected_at_height != height`, a correction whose `original_event_id` is not in the referenced purchase's `applied_event_ids` or whose fields differ from or do not resolve to the referenced original `TransferApplied` event, a resolution whose `resolved_height` differs from the applying height, or a reservation transition the reconciled canonical machine forbids after check 5 is satisfied, or a transition attempted at a boundary height where the deterministic close or expiry takes precedence |
| `UnauthorizedActor`            | Caller's authenticated DID is not the recorded buyer or seller for the transition (or, for a resolution, is not the active `AuthorityRef.authority_id`), an unauthenticated caller, or a deployment that cannot supply an authenticated caller identity (IA-11)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `VaultOrChainInvalid`          | Buyer vault, seller vault or chain does not exist, a vault owner differs from the recorded buyer or seller, a vault `asset_id` differs between the two vaults or is not the OCTO-W asset id, or a vault/chain mismatch                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `WindowNotClosed`              | Resolution attempted while the dispute is `Filed` or while `height < evidence_close_height`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |

### §Observability and Operations

- Every purchase, hold, settlement, dispute, resolution, authority replacement
  and correction emits a typed event with its height and timestamp; the event
  set is the audit record.
- Operational views: outstanding held value, hold age distribution, purchases
  in `Executing`, purchases in `Frozen`, open disputes, disputed value, slash
  events, and proof-holder record-access requests, grants and refusals.
- Alerts: holds or executions older than the policy window, a `Frozen` purchase
  without a reachable authority, `AuthorityUnavailable` refusals, governance
  replacement or correction attempts refused by proof or window checks,
  projection-vs-log divergence, a settlement missing its audit trail, and every
  proof-holder record-access grant and refusal.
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
  restricted to the buyer, the seller, the active authority, and an
  authenticated governance signer presenting a valid `GovernanceActionProof`
  bound to that purchase or dispute via `record_access_digest` (§Authority),
  verified as a quorum-3 proof over the recomputed digest (three distinct
  signers sorted ascending by `pubkey`, active at `proof.snapshot`, each
  signature valid over `record_access_digest`, and `proof.governance_set_hash`
  equal to `GovernanceRegistry::active_set_digest(proof.snapshot)`); public or
  aggregate views redact both DIDs.
  A governance signer is authenticated only by proving possession of a signer
  key in the verified proof and current active-set membership at the access
  height: the proof's snapshot MUST satisfy the height-freshness rule at the
  access height (a chain-backed access compares `proof.snapshot.block_height <=
height` and `height - proof.snapshot.block_height <=
governance_snapshot_max_age_blocks`; an off-chain MVE access height with no
  chain block height is refused `GovernanceSnapshotStale` without comparing the
  ledger sequence with `snapshot.block_height`; a failure is refused
  `GovernanceSnapshotStale`), the verifier resolves the current
  governance snapshot at the access height via
  `GovernanceRegistry::current_snapshot()` and requires the presenter's signer
  `pubkey` to be active at that snapshot via
  `GovernanceRegistry::lookup_at_snapshot(pubkey, &snapshot)` (otherwise refused
  `GovernanceProofInvalid`), and `proof.governance_set_hash` MUST equal
  `GovernanceRegistry::active_set_digest(proof.snapshot)`. A retired or single
  compromised key that is no longer active cannot read the record. The
  verifier then issues a fresh unpredictable `nonce: [u8; 32]` for that access
  request and records it as unused. The presenter signs the challenge
  `BLAKE3("cipherocto/marketplace/access-challenge/v1" || encode((record_id: [u8; 32], height: u64, nonce: [u8; 32])))`
  with that signer's key, using the §Data Structures inline encodings (raw
  32-byte `record_id` and `nonce`, big-endian `height`), where `record_id` is
  the `purchase_id` or `dispute_id` and `height` equals the verifier's current
  recorded height. The verifier checks the signature with
  `verify_governance_signature(proof.governance_algorithm_id, signer.pubkey,
challenge_digest, presenter_signature)` against a signer `pubkey` in the
  proof's signer set (so the presenter is one of the three proof signers and
  must also be active at the current snapshot), accepts at most one signature
  per issued nonce, and refuses an unknown, expired or reused nonce. The verifier persists the
  issued-nonce state across restarts and returns the issued nonce and current
  height to the presenter; a nonce expires when the verifier's current
  recorded height differs from the issued height. A proof copied from an audit
  event without a fresh presenter signature over the verifier-issued challenge
  is refused and does not authorize access. Every access request, grant and
  refusal emits an access audit event (record id, signer pubkey, height,
  decision) and is monitored; a proof-holder grant raises an alert. The
  purchase record therefore links buyer and seller only through the fields the
  transaction requires, and those fields are not broadly readable.
- `Purchase` and `Dispute` state records are retained while non-terminal and
  for a policy `audit_retention_secs` after terminal; an `Initiated` record
  that never reaches `Reserved` becomes terminal (`Expired`) at
  `initiated_deadline_height` and is retained under the same rule; archive exposes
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
configuration (policy parameters such as `hold_window_secs > 0`,
`execution_window_secs > 0`, `evidence_window_secs > 0`,
`authority_unavailable_secs > 0`, `block_interval_secs > 0`,
`governance_snapshot_max_age_blocks > 0` and the amount cap are validated at
creation, `PolicyInvalid`), identity stability (DID parse and
recorded parties; caller authentication IA-11; key rotation belongs to
RFC-0010/RFC-0968), and resource
availability (buyer balance IA-8, seller stake IA-6, replay store IA-3).

| #     | Assumption                                                                                                                                                                                                                                                                                                        | Where Relied Upon                                                     | Blast Radius if False                                                      | Mitigation / Status                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| ----- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------- | -------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| IA-1  | The vault substrate enforces at most one `TransferApplied` per non-null `settlement_ref`                                                                                                                                                                                                                          | §Settlement Preconditions check 4; §Lifecycle                         | A retry can release twice                                                  | Check 4 refuses until the constraint is landed; tracked to closure by Phase 1; TV-0986-1, TV-0986-2                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| IA-2  | The settlement hash binds cost, the RFC-0959 `SettlementReceipt` `receipt_id` and `router_signature` verify, the separate RFC-0959 v2.0 `SettlementEnvelope` `cost_vault_id`/`chain_id`/`cost` match the purchase, and the receipt is bound to the purchase (ask id, cost, cap root hash, chain, invocation_hash) | §Settlement Preconditions check 1; §Lifecycle                         | An unrelated, forged or cheaper receipt settles the purchase               | Check 1 recomputes `receipt_id`, verifies `router_signature` under `purchase.seller`, verifies the cost-binding RFC-0959 settlement hash and the separate v2.0 `SettlementEnvelope` `cost`/`cost_vault_id`/`chain_id` match, and refuses on any field mismatch (`SettlementPreconditionFailed`); tracks the landed cost-omitting hash and landed receipt shape to Phase 1; TV-0986-1, TV-0986-32                                                                                                                                               |
| IA-3  | A persistent replay index exists                                                                                                                                                                                                                                                                                  | §Settlement Preconditions check 2; §Algorithms                        | A replayed receipt is accepted                                             | Check 2 refuses without persistence; tracked to closure by Phase 1; TV-0986-2, TV-0986-11                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| IA-4  | One reservation machine exists                                                                                                                                                                                                                                                                                    | §Settlement Preconditions check 5; §Lifecycle                         | Two implementations disagree on a transition                               | Check 5 is closed and refuses until reconciliation; tracked to closure by Phase 1; TV-0986-26                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| IA-5  | A block height/sequence is available for every window                                                                                                                                                                                                                                                             | §Determinism Requirements                                             | Two nodes close differently                                                | Off-chain MVE uses its recorded ledger sequence for windows only, never as a governance snapshot block height (a governance action with no chain block height is refused `GovernanceSnapshotStale`); wall clock is not a fallback; TV-0986-10, TV-0986-13                                                                                                                                                                                                                                                                                      |
| IA-6  | The seller has a chain-scoped stake row with positive stake on `purchase.chain_id`, locked while any purchase for that seller on the chain is in a lock-holding state                                                                                                                                             | §Algorithms hold creation; §Settlement Preconditions check 6; §Amount | Slash does nothing or the seller withdraws before slash                    | Hold creation refuses `SellerStakeMissing` for an absent row and `SellerStakeInvalid` for a zero-stake row; the substrate locks the row and refuses withdrawal (check 6, tracked to closure by Phase 1); a `Valid` resolution re-reads the locked row; TV-0986-21, TV-0986-35, TV-0986-37                                                                                                                                                                                                                                                      |
| IA-7  | The governance quorum is honest/uncaptured and at least `GOVERNANCE_QUORUM` signers are active                                                                                                                                                                                                                    | §Authority; §Algorithms authority replacement                         | Frozen value or a released transfer is redirected                          | `GovernanceActionProof` quorum 3 over the domain-separated action digest or `record_access_digest` + height-fresh snapshot + height gates + audit elevation; ACCEPTED RISK for quorum compromise owned by RFC-0013/RFC-0968, closure deadline Phase 5 governance integration review, tracked by monitoring every `AuthorityReplacement`/`TransferCorrected`; TV-0986-18, TV-0986-25, TV-0986-34                                                                                                                                                |
| IA-8  | The buyer vault enforces available balance sufficiency and never goes negative                                                                                                                                                                                                                                    | §Algorithms hold creation; §Balance; I12                              | Over-spend or value creation                                               | Hold creation refuses with `InsufficientBalance`; release reuses the event-log projection; TV-0986-22                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| IA-9  | The vault/chain substrate is available and final enough for the recorded height                                                                                                                                                                                                                                   | §Settlement Preconditions checks 2–3; §Determinism                    | Release/refund at an unstable height or unavailable store                  | Checks 2–3 refuse on unavailable replay store or vault/chain mismatch; finality is a substrate precondition; tracked to closure by Phase 1 integration test                                                                                                                                                                                                                                                                                                                                                                                    |
| IA-10 | Node wall clocks may be skewed without affecting value decisions                                                                                                                                                                                                                                                  | §Determinism Requirements; §Lifecycle                                 | Nodes disagree on release or refund                                        | Wall-clock fields are observability only; all value branches compare stored heights; governance snapshot freshness is height-based; TV-0986-10, TV-0986-13, TV-0986-34                                                                                                                                                                                                                                                                                                                                                                         |
| IA-11 | The hosting deployment authenticates the caller identity (DID-key possession or verified session, RFC-0010) and passes it to the orchestrator                                                                                                                                                                     | §Lifecycle authorization predicate; §Security party impersonation     | A caller impersonates the buyer, seller or authority                       | Every transition compares the authenticated DID with the recorded party or, for a resolution, `active.authority_id`, and refuses `UnauthorizedActor` otherwise; a matching caller whose `Resolution` names another `authority_id`/`policy_version` is refused `AuthorityMismatch`; a deployment without authenticated caller identity refuses every transition; tracked to closure by Phase 1 caller-authentication test; TV-0986-7, TV-0986-18, TV-0986-28                                                                                    |
| IA-12 | The deployment's policy configuration (`amount_cap`, the eight window/interval parameters, `audit_retention_secs`) is trusted and validated at `Initiated` creation                                                                                                                                               | §Data Structures capture; §Algorithms purchase creation               | An unbounded amount or an unsatisfiable window admits or blocks a purchase | Non-representable duration quotients, an overflowing `initiated_deadline_height` sum at creation or anchor addition at its transition, and zero `hold_window_secs`, `execution_window_secs`, `evidence_window_secs`, `authority_unavailable_secs`, `block_interval_secs` or `governance_snapshot_max_age_blocks` are refused `PolicyInvalid`; the captured `amount_cap_micro_octo_w` bounds purchases; a policy change does not alter existing purchases or re-check their amount or windows; tracked to closure by Phase 1 configuration test |

## Security Considerations

| Threat                                     | Class         | Mitigation                                                                                                                                                                                                                                                                                                                                                                                            |
| ------------------------------------------ | ------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Consensus attacks                          | Consensus     | No marketplace consensus path of its own; settlement depends on chain finality and the recorded height trigger; cost/identities are bound to the settlement hash and a chain/vault mismatch refuses before any transfer (IA-9)                                                                                                                                                                        |
| Economic exploits                          | Economic      | Scale-0, positive, policy-capped amounts; strict-positive `Partial` components with exact conservation; buyer balance sufficiency (I12); seller stake precondition; audit/reconciliation; open bond policy tracked in Open Question 4                                                                                                                                                                 |
| Proof forgery                              | Proof         | Settlement receipt bound to the purchase (check 1) and persistent replay index; `GovernanceActionProof` verified against the recomputed action or `record_access_digest`, RFC-0968 active-set digest and quorum; evidence is an opaque commitment and manual classes still require a recorded authority resolution                                                                                    |
| Replay attacks                             | Replay        | Persistent replay index, one `TransferApplied` per non-null `settlement_ref`, idempotent transition keys; refuse without the store                                                                                                                                                                                                                                                                    |
| Determinism violations                     | Determinism   | Stored height/deadline fields with checked `u128` `ceil_div` formulas; disjoint window boundaries; wall clocks observability only; governance snapshot freshness height-based; RFC-0126 canonical encoding; RFC-0105 `Dqa` and the integer slash formula; TV-0986-10, TV-0986-13, TV-0986-24, TV-0986-30, TV-0986-31                                                                                  |
| Double release                             | Integrity     | One hold per purchase, one `TransferApplied` per non-null `settlement_ref`, idempotent retries                                                                                                                                                                                                                                                                                                        |
| Party impersonation                        | Authorization | Authorization predicate compares the caller's authenticated DID (RFC-0010 key or verified session, IA-11) against the recorded party or, for a resolution, `active.authority_id`; unauthenticated or mismatched callers are refused `UnauthorizedActor`, and a matching caller's `Resolution` naming another `authority_id` or `policy_version` is refused `AuthorityMismatch`; DID parse at creation |
| Stale or retired signer reads private DIDs | Authorization | Proof-holder access requires a quorum-3 `GovernanceActionProof` over `record_access_digest` whose signers are active at `proof.snapshot`, a proof snapshot fresh at the access height, current active-set membership via `lookup_at_snapshot` on the current governance snapshot, a single-use nonce challenge and an access audit event; TV-0986-27                                                  |
| Arbitrator capture or abandonment          | Authority     | Authority recorded at creation; explicit `GovernanceActionProof` replacement with height gate and `authority_replacement_digest`; no automatic outcome                                                                                                                                                                                                                                                |
| Governance capture or proof abuse          | Authority     | `GovernanceActionProof` quorum-3 active-set proof over the action or `record_access_digest`; replacement only after `authority_unavailable_height`; correction only inside `correction_close_height`; every action alerted (IA-7)                                                                                                                                                                     |
| Griefing by dispute / seller DoS           | Economic      | Bounded evidence window and authority review; policy bond/fee is an open parameter; a false-dispute reputation signal is not specified by this RFC (Open Question 7)                                                                                                                                                                                                                                  |
| Missing seller stake / evasion             | Admission     | Hold creation refuses an absent stake row (`SellerStakeMissing`) and a zero-stake row (`SellerStakeInvalid`); the seller stake lock (check 6) refuses withdrawal during a lock-holding purchase; a `Valid` resolution re-reads the locked row and leaves the buyer refund intact                                                                                                                      |
| Timeout theft                              | Liveness      | Deterministic execution deadline; `Executing → Expired` releases the hold; `Timeout` dispute is filed from `Executing`; refund requires an authorized resolution                                                                                                                                                                                                                                      |
| Amount or split abuse                      | Amount        | Scale-0, positive, policy-bounded validation at creation; strictly positive conserving split components                                                                                                                                                                                                                                                                                               |
| Chain or vault mismatch                    | Integrity     | Fail-closed vault/chain and owner check before any transfer; vault owner must equal the recorded buyer or seller                                                                                                                                                                                                                                                                                      |
| Operator error                             | Correctness   | Append-only `TransferCorrected` inside the correction window with `GovernanceActionProof`; original event retained; projection rebuilt from log                                                                                                                                                                                                                                                       |

## Adversarial Review

| Failure Mode                                                       | Impact                                                                                                | Mitigation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Duplicate release with the same `settlement_ref`                   | Buyer is debited twice or seller paid twice                                                           | Persistent replay index; one purchase attaches a given `settlement_ref`; `transfer_events` event-type discriminator and partial unique index on non-null `settlement_ref`; attachment is one transaction under a unique constraint on non-null `purchase.settlement_ref`, so the loser of a concurrent attachment is refused `ReplayDetected` with no state change; `ReplayDetected` at attachment and release                                                                                                                                                                                             |
| Valid dispute does not consume the receipt                         | The same receipt is released after a full refund                                                      | Every terminal resolution of a purchase with a receipt consumes it and records `settlement_ref` in the replay index (I11); pre-settlement disputes have no receipt; supersession recorded in check 5                                                                                                                                                                                                                                                                                                                                                                                                       |
| Refund writes a `TransferApplied`                                  | Buyer is “refunded” while the seller also receives the hold                                           | `Valid` releases the hold with no `TransferApplied`; separate stake slash; TV-0986-3                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Partial split does not conserve or has an invalid component        | Value is created or destroyed                                                                         | Exact sum (`SplitDoesNotConserve`), strictly positive bounds (`SplitComponentInvalid`); TV-0986-6, TV-0986-7, TV-0986-12                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Unauthorized or mismatched authority resolves                      | Held value is redirected                                                                              | Active `AuthorityRef` recorded; the caller's authenticated DID must equal `active.authority_id` (`UnauthorizedActor`); a `Resolution` whose `authority_id` or `policy_version` differs is refused `AuthorityMismatch`                                                                                                                                                                                                                                                                                                                                                                                      |
| Resolution before the evidence window closes                       | Authority rules without evidence                                                                      | Resolution refused while `Filed` or below `evidence_close_height` (`WindowNotClosed`); no authority override of close                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Wall-clock-driven close on skewed nodes                            | Nodes disagree on release or refund                                                                   | Stored height/deadline fields with deterministic formulas; wall-clock fields are observability only; TV-0986-10, TV-0986-13                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Executing has no exit when a seller aborts                         | Buyer hold locked forever; `Timeout` unreachable                                                      | `Executing → Expired` at `execution_deadline_height`; dispute filing from `Executing`; `Timeout` reachable; TV-0986-16, TV-0986-17                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Deterministic trigger inputs absent from records                   | Two nodes cannot compute the same close                                                               | `settled_height`, deadlines and window closes stored in `Purchase`/`Dispute`; TV-0986-13                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Receipt consumption conflicts with RFC-0960                        | Implementations diverge on replay state after a Valid dispute                                         | RFC-0986 supersedes RFC-0960 §2.4/§4 for marketplace purchases; check 5 lists the reconciliation; I11, TV-0986-3, TV-0986-11                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Correction authority expires before a wrong release can occur      | A wrong release is not correctable                                                                    | Correction authorized inside `[released_height, correction_close_height]` by `GovernanceActionProof`; `CorrectionWindowClosed`; TV-0986-25                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Correction names arbitrary vaults, amount or chain                 | Correction redirects supply or applies to another purchase                                            | `TransferCorrection` fields must equal the referenced `TransferApplied` event on the same `(purchase_id, chain_id)`; mismatch refused `TransitionNotAllowed`; replay key is `(chain_id, original_event_id)`; TV-0986-25                                                                                                                                                                                                                                                                                                                                                                                    |
| Correction references another purchase's pre-settlement transfer   | Two purchases share vaults and amount with `settlement_ref = None` and one voids the other's transfer | `original_event_id` is the 32-byte `transfer_events.event_id` recorded in the owning purchase's `applied_event_ids` at append; correction requires membership in the referenced purchase's `applied_event_ids`; a non-member is refused `TransitionNotAllowed`; TV-0986-25, TV-0986-38                                                                                                                                                                                                                                                                                                                     |
| Credited funds spent before a correction                           | A wrong release cannot be voided and the projected balance would underflow                            | The correction fold must keep the credited `to_vault`'s event-log projection non-negative (RFC-0960-v37) and its available balance non-negative (§Balance); otherwise refused `InsufficientBalance` with no `TransferCorrected` appended; released funds are not locked and the case is a residual risk, monitored by alerting `InsufficientBalance` on correction; TV-0986-25, TV-0986-38                                                                                                                                                                                                                 |
| Concurrent attachment of one `settlement_ref` to two purchases     | Both pass a read-scan check and one purchase strands in `Settled`/`Auditable`/`Frozen`                | `Executing → Settled` is one transaction that writes `purchase.settlement_ref` under the purchase-store unique constraint on non-null `settlement_ref`; the loser is refused `ReplayDetected` with no state change; TV-0986-2                                                                                                                                                                                                                                                                                                                                                                              |
| Wrong `Valid` refund or slash has no transfer to correct           | A wrong `Valid` outcome cannot be reversed by `TransferCorrected`                                     | Correction covers applied transfers only; a `Valid` resolution appends none; recorded residual risk; monitor resolutions and `AuthorityReplacement`; TV-0986-25                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Non-atomic multi-effect resolution                                 | Half-applied refund/slash or consumed receipt on refusal                                              | Terminal resolutions validate before writing and commit all effects in one transaction; a refusal leaves `Frozen`; TV-0986-3, TV-0986-21                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Missing seller stake row at resolution                             | Slash/refund outcome undefined                                                                        | Hold creation refuses `SellerStakeMissing` / `SellerStakeInvalid`; the stake lock (check 6) prevents withdrawal; a `Valid` resolution re-reads the locked row, refuses only an absent row `SellerStakeMissing` atomically, and still refunds an already-banned zero-stake seller; TV-0986-21, TV-0986-35, TV-0986-37                                                                                                                                                                                                                                                                                       |
| Seller withdraws stake during an active purchase                   | Slash evasion or buyer refund lock                                                                    | The seller stake lock (check 6) refuses withdrawal while any purchase for the seller on `chain_id` is in a lock-holding state; a terminal transition releases only that purchase's lock and the row stays locked until no lock-holding purchase remains; TV-0986-37                                                                                                                                                                                                                                                                                                                                        |
| Vault owner or asset differs from the recorded party               | Buyer debits a third-party vault or redirects payment                                                 | Hold creation and release require the buyer vault owner to be `buyer`, the seller vault owner to be `seller`, and both vaults to carry the same OCTO-W `asset_id` derived per RFC-0105; mismatch refused `VaultOrChainInvalid`; TV-0986-23                                                                                                                                                                                                                                                                                                                                                                 |
| Buyer balance below the held amount                                | Over-spend or negative balance                                                                        | Hold creation refuses `InsufficientBalance`; I12; TV-0986-22                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Degenerate `Partial` endpoints or non-scale-0 component            | Zero-value transfer or slash-free full refund                                                         | Components must be scale-0 and strictly positive; `SplitComponentInvalid`; TV-0986-7, TV-0986-12                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Governance replacement unspecified or unauthenticated              | Frozen value redirected or never recoverable                                                          | `GovernanceActionProof` quorum 3 over `authority_replacement_digest`, `AuthorityReplacement`, `authority_unavailable_height`; TV-0986-18, TV-0986-34                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Authority unavailable has no triggering operation                  | Error variant unreachable                                                                             | A resolution attempt while unavailable returns `AuthorityUnavailable` and leaves `Frozen`; TV-0986-18                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Purchase or dispute identifier reuse                               | Idempotency collision or duplicate dispute                                                            | Exact domain-separated derivations, `purchase_nonce`, `DuplicatePurchase` / `DuplicateDispute`; TV-0986-19, TV-0986-20                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Check 5 gate undecidable while no canonical machine exists         | Hold creation cannot be implemented safely                                                            | Check 5 is closed and refuses with `SettlementPreconditionFailed` until reconciliation; `TransitionNotAllowed` after it; TV-0986-26                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Privacy linkage claim with no record-level rule                    | Buyer-seller DIDs exposed beyond the transaction                                                      | `Visibility` field; proof-holder access requires a quorum-3 `GovernanceActionProof` over `record_access_digest`, a proof snapshot fresh at the access height, current active-set membership, a single-use presenter key-possession challenge and an access audit event that alerts on grant; public views redact DIDs; TV-0986-27                                                                                                                                                                                                                                                                          |
| Purchase transition executes an unpermitted reservation transition | Two reservation machines disagree on state                                                            | §Settlement Preconditions check 5 closed gate; mapping table after reconciliation; TV-0986-26                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Settlement receipt is not bound to the purchase                    | Another or cheaper settlement releases the held amount                                                | Check 1 pins the RFC-0959 `SettlementReceipt` shape, recomputes `receipt_id`, verifies `router_signature` under `purchase.seller`, requires a cost-binding settlement hash, and separately verifies the RFC-0959 v2.0 `SettlementEnvelope` for the same ask and cost with `cost_vault_id` and chain matching the purchase, and requires ask id, cost, cap root hash and `invocation_hash` to match the purchase; `invocation_hash` is BLAKE3 over the purchase-invocation domain concatenated with `purchase_id`, binding the receipt to the purchase instance; `SettlementPreconditionFailed`; TV-0986-32 |
| Window boundary admits two competing transitions at one height     | Two nodes reach different outcomes at the boundary                                                    | Audit dispute `< audit_close_height`; execution/settlement `< deadline`; close/expiry takes precedence at the boundary; TV-0986-31                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Executing-origin dispute has no settlement receipt                 | I11 makes a pre-settlement resolution unimplementable                                                 | Pre-settlement disputes have `settlement_ref = None` and consume no receipt; effects bounded by `dispute_id`; TV-0986-33                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Timeout ruling precedes the execution deadline                     | Seller slashed while still within the contractual deadline                                            | Executing-origin `evidence_close_height` is at least `execution_deadline_height`; TV-0986-36                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Chain not recorded on the purchase                                 | Slash targets an indeterminate chain-scoped stake row                                                 | Purchase stores `chain_id`; vaults, stake row and settlement must match it; `purchase_id` includes `chain_id`; TV-0986-35                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Governance proof minted for another action or stale snapshot       | Frozen value redirected with an unrelated quorum proof                                                | Domain-separated action digest (or `record_access_digest`) recomputed from the action or record; height snapshot freshness; replacement authority must be configured with matching kind; `GovernanceProofInvalid`/`GovernanceSnapshotStale`/`AuthorityMissing`; TV-0986-18, TV-0986-34                                                                                                                                                                                                                                                                                                                     |
| Zero-stake seller row defeats the slash                            | Seller transacts un-slashable                                                                         | Hold creation refuses zero `stake_micro_octo_w` / `initial_stake_micro_octo_w` with `SellerStakeInvalid`; the stake lock (check 6) prevents withdrawal during an active purchase; TV-0986-35, TV-0986-37                                                                                                                                                                                                                                                                                                                                                                                                   |
| Deadline arithmetic overflows `u64`                                | Debug/release nodes diverge or panic                                                                  | Checked `u128` `ceil_div` and height addition; overflow refused `PolicyInvalid`; TV-0986-31                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Authority kind admits a class it cannot resolve                    | Automatic authority resolves manual-only garbage evidence                                             | Authority kind recorded; class admissibility checked at filing and resolution; `ReasonClassNotAllowed`; TV-0986-35                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |

## Adversary Analysis

### Decision Table

Each row answers the 5-Question Adversary Test: who benefits, what it costs
them, what they gain, the defense and its cost/false-positive rate, and whether
the residual risk is acceptable and what monitoring detects it.

| ID  | Decision                                                    | Q1 Beneficiary                                                                                                                                                                                                                                                                      | Q2 Cost to Attacker                                                                                                                                                                                                                                              | Q3 Gain if Successful                                                                                     | Q4 Defense (cost to legit op; false-positive rate)                                                                                                                                                                                                                                                                                                                                                                                                                                      | Q5 Residual Risk (acceptable? monitoring)                                                                                                                                                                                                                                                                                                                                                                        |
| --- | ----------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A1  | Buyer may file a dispute that freezes payment               | Malicious buyer                                                                                                                                                                                                                                                                     | DID identity + evidence commitment + dispute bond/fee (open) + reputation signal (not yet specified)                                                                                                                                                             | Avoid payment up to the policy-capped amount                                                              | Evidence window + authority review; cost: one window and one review; false-positive rate not measured; a freeze lasts until resolution or, past `authority_unavailable_height`, until a governance replacement (A11)                                                                                                                                                                                                                                                                    | Bond policy unresolved (Open Question 4); acceptable only while the authority remains available to resolve; the freeze lasts until resolution and, past `authority_unavailable_height`, until a governance replacement (A11); monitor dispute rate per buyer and reversed outcomes                                                                                                                               |
| A2  | Seller may begin execution and abort                        | Malicious seller                                                                                                                                                                                                                                                                    | Chain-scoped stake slash only if the buyer files a dispute resolved `Valid` (per-offense pct capped at 100%; permanent ban at 50% cumulative loss) + DID identity + hold lock until deadline                                                                     | Lock buyer funds until `execution_deadline_height`; payment without delivery requires an `Invalid` ruling | `Executing → Expired` at `execution_deadline_height` releases the hold; buyer dispute from `Executing`; `Valid` refunds and slashes; cost: one deadline window; false-positive rate depends on policy window (slow-but-honest sellers must settle before deadline)                                                                                                                                                                                                                      | Quality disputes rely on manual authority; acceptable with deadline + dispute + slash; monitor aged `Executing` and expiry rate                                                                                                                                                                                                                                                                                  |
| A3  | Compromised authority resolves a dispute                    | Compromised authority key holder                                                                                                                                                                                                                                                    | One compromised authority signing key in the identity layer (key theft and rotation cost; 0 marketplace stake); resolution must match active `AuthorityRef` and policy version                                                                                   | Redirect held value up to the policy cap                                                                  | Recorded authority + version match; governance replacement requires quorum proof; correction window + audit; cost: one resolution review; false-positive rate low                                                                                                                                                                                                                                                                                                                       | Authority key compromise is out of scope for the marketplace layer; not acceptable alone — requires monitoring of resolutions/corrections and identity-layer rotation                                                                                                                                                                                                                                            |
| A4  | Relayer re-submits a settlement receipt                     | Replaying relayer or buyer                                                                                                                                                                                                                                                          | One transaction fee and block latency per submission; 0 credential or stake cost; each replayed `(event, nonce)` yields the same receipt id and is refused without moving value                                                                                  | Double release of the held amount                                                                         | Persistent replay index + unique `TransferApplied` per non-null `settlement_ref`; cost per submission negligible; false-positive rate zero for unique refs                                                                                                                                                                                                                                                                                                                              | Requires the relay path to call the same guard; acceptable; monitor `ReplayDetected` and transport warnings                                                                                                                                                                                                                                                                                                      |
| A5  | Governance replaces authority or corrects a transfer        | Captured governance quorum (≥3 signers)                                                                                                                                                                                                                                             | Compromise of 3 distinct active signers at a recorded snapshot (no marketplace stake cost)                                                                                                                                                                       | Redirect frozen value or alter a released transfer                                                        | `GovernanceActionProof` quorum-3 over the recomputed `authority_replacement_digest` or `transfer_correction_digest`, height-fresh snapshot and active-set digest; replacement only at/after `authority_unavailable_height`; correction only inside correction window; cost: proof verification per action, low; false-positive rate not applicable                                                                                                                                      | Not acceptable alone on quorum compromise; owned by RFC-0013/RFC-0968; monitor and alert every `AuthorityReplacement`, `TransferCorrected` and refused proof                                                                                                                                                                                                                                                     |
| A6  | Buyer spams disputes to deny seller service                 | Malicious buyer                                                                                                                                                                                                                                                                     | Policy dispute bond/fee (open) + DID + bounded evidence window                                                                                                                                                                                                   | Freeze seller payment until the dispute resolves, and longer if the authority becomes unavailable         | Bounded evidence window + authority review; cost: one window and review per dispute; false-positive rate not measured                                                                                                                                                                                                                                                                                                                                                                   | Without a bond the cost is near zero; acceptable only while the authority remains available to resolve, since past `authority_unavailable_height` the freeze persists until governance replacement (A11); monitor dispute frequency per buyer                                                                                                                                                                    |
| A7  | Seller without a positive stake row transacts               | Stake-evading seller                                                                                                                                                                                                                                                                | Must hold a seller DID, a listing and a chain-scoped stake row with positive `stake_micro_octo_w` and `initial_stake_micro_octo_w`, locked for every active purchase; one lookup                                                                                 | Avoid slash collateral                                                                                    | Hold creation refuses `SellerStakeMissing` and `SellerStakeInvalid`; the stake lock (check 6) refuses withdrawal while a purchase is in a lock-holding state; resolution re-reads the locked row; cost: one lookup; false-positive rate zero for registered positive-stake sellers                                                                                                                                                                                                      | Acceptable on the marketplace path; registration/listing gate remains with RFC-0900/RFC-0918; monitor `SellerStakeMissing` / `SellerStakeInvalid` refusals                                                                                                                                                                                                                                                       |
| A8  | Buyer and seller collude to wash-trade                      | Colluding buyer/seller pair                                                                                                                                                                                                                                                         | Two DIDs + settlement fees + seller stake locked (not at risk without a dispute)                                                                                                                                                                                 | Inflate reputation/volume up to the per-purchase cap                                                      | Per-purchase policy cap, audit trail, event-log reconciliation; cost: fees per trade and cap-limited volume; false-positive rate unknown (repeat buyers limited by cap)                                                                                                                                                                                                                                                                                                                 | Reputation farming only partly mitigated; no reputation signal is specified in this RFC — Open Question 7; acceptable only with monitoring and RFC-0968 work                                                                                                                                                                                                                                                     |
| A9  | Forged dispute evidence or settlement proof                 | Malicious buyer, seller or relayer                                                                                                                                                                                                                                                  | BLAKE3 preimage or Ed25519 signature forgery (~2^256 or ~2^128 work); a captured receipt replay costs only a transaction fee and is refused `ReplayDetected`; manual-class evidence requires convincing the authority                                            | False dispute or refund                                                                                   | Settlement receipt bound to the purchase fields (check 1), cost bound into the settlement hash, receipt verification, persistent replay index; `GovernanceActionProof` digest and active-set verification; manual authority judges evidence; cost: verification per resolution; false-positive rate depends on manual review                                                                                                                                                            | Off-chain evidence for `GarbageResponse` is manually judged; acceptable with recorded authority resolution and audit monitoring                                                                                                                                                                                                                                                                                  |
| A10 | Buyer or seller DID key is compromised                      | Key thief                                                                                                                                                                                                                                                                           | One compromised party DID key in the identity layer (key theft and rotation cost; 0 marketplace stake)                                                                                                                                                           | Redirect payment or lock funds                                                                            | DID authentication on transitions; unique ids/nonces; cost: none extra; false-positive rate not applicable                                                                                                                                                                                                                                                                                                                                                                              | Identity key compromise is outside this RFC (RFC-0010/RFC-0968); not acceptable alone — requires identity-layer key rotation and audit monitoring                                                                                                                                                                                                                                                                |
| A11 | Authority abandons or becomes unavailable                   | Absent or malicious authority                                                                                                                                                                                                                                                       | Authority can simply not rule; no marketplace stake or bond cost                                                                                                                                                                                                 | Buyer funds and seller payment stay locked in `Frozen` indefinitely                                       | Recorded `authority_unavailable_height`; governance replacement with `GovernanceActionProof` quorum 3; observable alerts on `AuthorityUnavailable` and aged `Frozen`; no automatic release; cost: one quorum proof; false-positive rate not applicable                                                                                                                                                                                                                                  | Residual indefinite freeze until governance acts; acceptable only while governance is responsive; monitor aged `Frozen`, `AuthorityUnavailable` and failed replacement proofs                                                                                                                                                                                                                                    |
| A12 | Retired or compromised governance signer reads private DIDs | Holder of a quorum of three governance signer keys active at a fresh proof snapshot, one of which is also active in the current governance snapshot and signs the presenter challenge (or a captured valid quorum-3 proof plus a currently active key from that proof's signer set) | Compromise of 3 distinct governance signers active at `proof.snapshot`, one of which must also be active at the current governance snapshot and sign the challenge (no marketplace stake); proof snapshot fresh at the access height; single-use nonce challenge | Read buyer and seller DIDs on a purchase or dispute                                                       | `GovernanceActionProof` quorum 3 over `record_access_digest`, proof snapshot fresh at the access height, proof signers active at `proof.snapshot`, presenter is one of the three proof signers and active at the current governance snapshot via `GovernanceRegistry::lookup_at_snapshot`, single-use verifier-issued nonce with presenter signature, access audit event and alert; cost: proof verification plus one signature per access; false-positive rate zero for active signers | Read-only access; one retired or compromised key is insufficient, a proof whose signers are not active at `proof.snapshot` or a presenter not active at the current snapshot is refused `GovernanceProofInvalid`; the residual is quorum compromise (A5, IA-7), owned by RFC-0013/RFC-0968; access is monitored and every grant and refusal alerts; acceptable with identity-layer rotation (RFC-0010, RFC-0968) |

### Severity Classification

Aligns with `docs/BLUEPRINT.md` §Adversarial Review Process. Severity and class
are two axes; a round's verdict reads the class.

| Class           | What it is about                                                                                                                                                                               | May it be CRITICAL or HIGH? |
| --------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------- |
| **Substantive** | The business the RFC targets: its derivation, wire and byte layout, test vectors, requirements, security property, admission surface, and what an implementer must build or must not build     | Yes                         |
| **Drift**       | A substantive-class falsehood located outside the RFC, in a dependent RFC, a mission, or a source comment that restates it                                                                     | No                          |
| **Meta**        | Process and document-structure conformance: missing required sections, template conformance, review-round records, index presence, version pins, frontmatter, promotion                        | No                          |
| **Sweep**       | Housekeeping: author and maintainer fields, handles, formatting, padding, whitespace, heading style, typos, spelling, wording, version-history phrasing, citation style, line-number citations | No                          |

| Severity     | Definition (substantive findings)                                                                                                                                      | Action                   |
| ------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------ |
| **CRITICAL** | Breaks the specification: consensus-breaking, a security vulnerability, a spec violation, or a wire shape two implementations would disagree on                        | MUST fix before Accept   |
| **HIGH**     | Makes the specification wrong or unimplementable as written: an incorrect type, a claim source contradicts, a requirement stated as enforced with no enforcement point | SHOULD fix before Accept |
| **MEDIUM**   | Incomplete substantive coverage, an unstated assumption, a naming inconsistency inside the specification                                                               | SHOULD fix               |
| **LOW**      | Any Drift, Meta or Sweep finding that is recorded rather than fixed                                                                                                    | NICE to fix              |

### Multi-Round Review

This RFC touches token economics, state machines, authority-granting roles and a
slashing policy, so multi-round adversarial review is REQUIRED per
`docs/BLUEPRINT.md` §Adversarial Review Process. Each round runs independent
read-only lenses; a round FAILS while it has at least one Substantive finding,
and the loop stops only on a PASS round. Per-round dispositions are recorded in
§Version History; review artifacts live in `docs/reviews/` (gitignored).

## Economic Analysis

Holding funds creates a float and a lock on buyer capital. The protocol bears:

- capital lockup for the audit window (default 24 hours in RFC-0960 §4 for the
  AI marketplace);
- the cost of a wrong seller transfer (an `Invalid` or `Partial` release),
  which must be correctable rather than silently retained, within the bounded
  post-release correction window while the credited vault still holds the
  corrected balance; a correction that would drive the credited vault's
  event-log projection or available balance negative is refused
  `InsufficientBalance` because released funds are not locked, a
  wrong `Valid` refund or slash has no transfer event for `TransferCorrected`
  to reference, and both are recorded as residual risks;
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

| ID         | Property                                                    | Expected                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ---------- | ----------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| TV-0986-1  | Hold then release                                           | Available balance decreases by the amount; one `TransferApplied` exists                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| TV-0986-2  | Duplicate release with the same `settlement_ref`            | Attachment of a `settlement_ref` already in the replay index or attached to another purchase is refused `ReplayDetected`; a concurrent second attachment loses the non-null `settlement_ref` unique constraint and is refused `ReplayDetected` with no state change; a repeated release is refused `ReplayDetected`; still one `TransferApplied`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| TV-0986-3  | Valid dispute                                               | Buyer hold released with no `TransferApplied`; receipt consumed and `settlement_ref` in replay index; slash appended to seller stake ledger; outcome `Refunded`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| TV-0986-4  | Invalid dispute                                             | One `TransferApplied` to seller; receipt consumed; outcome `CompletedAfterDispute`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| TV-0986-5  | Partial dispute                                             | One transfer of `seller_amount_micro_octo_w`; receipt consumed; remainder released; sum equals held amount; outcome `PartiallyRefunded`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| TV-0986-6  | Partial split sum mismatch                                  | Refused by `SplitDoesNotConserve`; no transfer, hold release or receipt consumption                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| TV-0986-7  | Unauthorized transition caller                              | A caller whose authenticated DID is not the recorded buyer or seller for the transition, or (for a resolution) is not the active `AuthorityRef.authority_id`, is refused `UnauthorizedActor`; an unauthenticated caller and a deployment without an authenticated caller identity are refused `UnauthorizedActor` with no state change; a caller matching the active authority whose `Resolution` names another `authority_id` or `policy_version` is refused `AuthorityMismatch` (TV-0986-28)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| TV-0986-8  | Resolution before the evidence window closes                | Refused by `WindowNotClosed` while the dispute is `Filed` and while `height < evidence_close_height`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| TV-0986-9  | Authority missing at purchase creation                      | Refused `AuthorityMissing` at `Initiated` creation; no `Purchase` record written and no hold created                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| TV-0986-10 | Two nodes with skewed wall clocks at the window boundary    | Same close decision; only stored heights compared                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| TV-0986-11 | Valid dispute, then release with the same `settlement_ref`  | Refused by `ReplayDetected`; no second transfer, refund or slash                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| TV-0986-12 | Partial component negative, zero, non-scale-0 or above held | Refused by `SplitComponentInvalid`; no write occurs                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| TV-0986-13 | Deterministic close formula                                 | `settled_height = 100`, `audit_window_secs = 86400`, `block_interval_secs = 12` gives `audit_close_height = 100 + ceil_div(86400, 12) = 7300`; both nodes read not-closed at height 7299 and closed at height 7300                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| TV-0986-14 | Hold expiry and cancellation outcomes                       | `Reserved` at `hold_deadline_height` becomes `Expired` with hold released and outcome `Expired`; an `Initiated` purchase at `initiated_deadline_height` becomes `Expired` with no value moved and no lock released; `Initiated → Cancelled` sets outcome `Cancelled`; `Reserved → Cancelled` releases hold and sets outcome `Cancelled`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| TV-0986-15 | Zero audit window                                           | `audit_window_secs = 0` gives `Settled → Released` at `settled_height`, outcome `Completed`, no `Auditable` phase and no dispute window                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| TV-0986-16 | Execution expiry                                            | `Executing` with no dispute filed at `execution_deadline_height` becomes `Expired`, releases the hold, outcome `Expired`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| TV-0986-17 | `Timeout` dispute from `Executing`                          | Buyer files `Timeout` at `height < execution_deadline_height`; purchase becomes `Frozen` with dispute `Filed`, `settlement_ref = None`, and `evidence_close_height = max(filed_height + ceil_div(evidence_window_secs, block_interval_secs), execution_deadline_height)`; `Valid` refunds and slashes with no receipt consumption                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| TV-0986-18 | Authority replacement and unavailability                    | At/after `authority_unavailable_height` with no replacement, a resolution is refused `AuthorityUnavailable`, purchase stays `Frozen`, receipt unconsumed; below that height a replacement is refused `TransitionNotAllowed`; invalid proof refused `GovernanceProofInvalid`; stale/future snapshot refused `GovernanceSnapshotStale`; `previous` mismatch refused `AuthorityMismatch`; replacement after the active authority already resolved refused `TransitionNotAllowed`; valid `GovernanceActionProof` at/after `authority_unavailable_height` appends `AuthorityReplacement`; subsequent resolution matches the replacement, a caller whose authenticated DID is the original (now inactive) authority is refused `UnauthorizedActor`, and a `Resolution` record naming the original authority is refused `AuthorityMismatch`; `authority_unavailable_height` is stored on the `Dispute` at filing; `replaced_at_height != height` or `replacement == previous` is refused `TransitionNotAllowed`; a replayed replacement proof after replacement is refused `AuthorityMismatch`; a replacement naming an unresolvable configured authority is refused `AuthorityMissing` and a configured kind mismatch `AuthorityMismatch`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| TV-0986-19 | Duplicate purchase and identifier reuse                     | Same `purchase_id` on another active or terminal purchase record, including an `Initiated` record, is refused `DuplicatePurchase` at `Initiated` creation with no record written; a new `purchase_nonce` derives a distinct `purchase_id`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| TV-0986-20 | Duplicate dispute filing                                    | Repeat filing yielding the same `dispute_id` returns the existing dispute idempotently; a new dispute for a purchase with an existing dispute is refused `DuplicateDispute`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| TV-0986-21 | Seller stake row missing or zero                            | Hold creation without a chain-scoped stake row is refused `SellerStakeMissing`; a zero `stake_micro_octo_w` or `initial_stake_micro_octo_w` row is refused `SellerStakeInvalid`; a forced `Valid` resolution without the row is refused `SellerStakeMissing` atomically: no receipt consumption, transfer, refund or slash, purchase remains `Frozen`; the seller stake row is locked for a lock-holding purchase and a withdrawal attempt is refused; a `Valid` resolution against a zero-stake, slashed-and-banned seller still refunds the buyer and records no further slash                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| TV-0986-22 | Buyer balance below hold amount                             | Hold creation is refused `InsufficientBalance`; no hold created and available balance unchanged (I12)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| TV-0986-23 | Invalid party, vault or chain                               | Unparseable buyer/seller DID refused `PartyInvalid`; missing vault, a buyer/seller vault owned by a different DID, a chain mismatch, or a vault `asset_id` mismatch or non-OCTO-W asset refused `VaultOrChainInvalid`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| TV-0986-24 | Slash arithmetic rounding                                   | Stake `1_000_001` micro-octo-w, `offense_count = 0` gives `pct_micro = 100_000`, `penalty = floor(1_000_001 * 100_000 / 1_000_000) = 100_000`, remaining `900_001`, `offense_count = 1`, `cumulative_loss_pct_micro = floor(100_000 * 1_000_000 / 1_000_001) = 99_999`; next `pct_micro = 150_000`; truncated toward zero                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| TV-0986-25 | Correction window                                           | A correction on a purchase that is not in state `Released` is refused `TransitionNotAllowed` before any window comparison; a valid `GovernanceActionProof` correction at `released_height <= height <= correction_close_height` appends `TransferCorrected` with `original_event_id` the 32-byte `transfer_events.event_id` listed in `purchase.applied_event_ids`, voids the original transfer for the balance projection (restoring the pre-transfer balances when the current balances cover the removal) while the `TransferCorrected` row itself contributes nothing to either vault's SUM projection, and leaves the outcome unchanged; a pre-settlement `Invalid` transfer with `settlement_ref = None` is corrected using the Option `None` byte in the digest; at `height < released_height` or `height > correction_close_height` refused `CorrectionWindowClosed`; invalid proof refused `GovernanceProofInvalid`; stale/future snapshot refused `GovernanceSnapshotStale`; a correction whose `corrected_at_height` differs from `height`, whose `original_event_id` is not in `purchase.applied_event_ids` or does not identify a `TransferApplied` event of the chain, or whose `settlement_ref`, vault ids or amount differ from that original is refused `TransitionNotAllowed`; a correction whose correction fold would drive the credited vault's event-log projection or available balance negative is refused `InsufficientBalance` with no `TransferCorrected` appended; a concurrent or repeated second correction for the same `(chain_id, original_event_id)` fails the `transfer_corrections` primary key `(chain_id, original_event_id)` or replay check and is refused `ReplayDetected` with no `TransferCorrected` appended; for a clean release `released_height` is the deterministic close height (`settled_height` for the zero window, `audit_close_height` for the audit close) and for a post-dispute release `released_height = resolution.resolved_height`, so `correction_close_height` is identical on every node |
| TV-0986-26 | Check 5 closed gate and post-reconciliation refusal         | While reservation reconciliation is unresolved, hold creation is refused `SettlementPreconditionFailed` with no state change; after reconciliation, an unpermitted reservation/purchase transition is refused `TransitionNotAllowed`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| TV-0986-27 | Record visibility, redaction and retention                  | `Purchase` and `Dispute` default to `Private`; public/aggregate views redact buyer and seller DIDs; the access proof is verified as a quorum-3 `GovernanceActionProof` over the recomputed `record_access_digest`: a proof with fewer or more than three signers, duplicate or unsorted signers, a signer not active at `proof.snapshot`, a signature that does not verify over `record_access_digest`, a `governance_set_hash` differing from `active_set_digest(proof.snapshot)` or a proof minted for another `record_type_tag`, `record_id`, `purchase_id` or `chain_id` is refused `GovernanceProofInvalid`; a governance proof holder without a fresh verifier-issued nonce signature is refused, a proof snapshot stale at the access height is refused `GovernanceSnapshotStale`, a presenter whose signer key is not active in the current governance snapshot at the access height is refused `GovernanceProofInvalid`, a reused, expired or unknown nonce is refused, and a fresh signature over the typed `(record_id, height, nonce)` challenge by a currently active proof signer at the current height with an unused nonce is admitted (the verifier persists nonce state and a nonce expires when the current recorded height advances); every request, grant and refusal writes an access audit event; no prompt content is stored; archive exposes `evidence_hash` only                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| TV-0986-28 | Authority mismatch before any replacement                   | Resolution naming a different authority id or policy version than the active `AuthorityRef` is refused `AuthorityMismatch`; no value moves; an `AuthorityReplacement` whose `previous` differs from the active `AuthorityRef` is refused `AuthorityMismatch`; a configured authority kind that differs from the stored `AuthorityRef.kind` is refused `AuthorityMismatch`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| TV-0986-29 | Slash cumulative loss and permanent ban                     | Initial stake `1_000_000`; offenses 0–2 leave `900_000`, `765_000`, `592_875` with cumulative `100_000`, `235_000`, `407_125`; offense 3 has `pct_micro = 337_500`, `penalty = floor(592_875 * 337_500 / 1_000_000) = 200_095`, remaining `392_780`, `cumulative_loss_pct_micro = 607_220 >= PERMANENT_BAN_AT_MICRO`, so the seller is permanently banned; hold creation is refused `SellerBanned` and a `Valid` resolution applies the buyer refund and records no further slash                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| TV-0986-30 | Byte-exact identifier vectors                               | `listing_ref = 0x11` repeated 32 bytes, `chain_id = 0x22` repeated 32 bytes, `buyer = "did:octo:buyer"`, `seller = "did:octo:seller"`, `authority.authority_id = "did:octo:authority"`, `policy_version = 1`, `amount_micro_octo_w = Dqa(1_000_000, 0)`, `purchase_nonce = 1` encode to a 151-byte tuple whose `domain` concatenated with `encode(tuple)` is a 185-byte preimage and hashes to `purchase_id = 66824c1ca507a5053a925e4a9c749c6b27ee328a436d99ec1fcb8b9151071569`; a `Timeout` dispute with `raised_by = "did:octo:buyer"` and `evidence_hash = 0x33` repeated 32 bytes encodes to an 83-byte tuple whose preimage is 116 bytes and hashes to `dispute_id = 2b0c9d5313f2ca87be7c76592e4d0070292744d983919f3855be3bbe7771ade5`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| TV-0986-31 | Window boundaries and checked deadlines                     | At `height == initiated_deadline_height` expiry takes precedence and hold creation/cancel are refused `TransitionNotAllowed`; at `height == audit_close_height` a dispute is refused `TransitionNotAllowed` and the deterministic release proceeds; at `height == hold_deadline_height` expiry takes precedence and begin/cancel are refused `TransitionNotAllowed`; at `height == execution_deadline_height` expiry takes precedence and settle/dispute are refused `TransitionNotAllowed`; at creation every duration quotient `ceil_div(window_secs, block_interval_secs)` and `created_height + ceil_div(hold_window_secs, block_interval_secs)` is checked against `u64`, and a non-representable quotient or overflowing creation sum refuses `PolicyInvalid` with no record written, while each later transition validates its own anchor height addition against `u64` and refuses `PolicyInvalid` before any state change; zero `hold_window_secs`, `execution_window_secs`, `evidence_window_secs`, `authority_unavailable_secs`, `block_interval_secs` or `governance_snapshot_max_age_blocks` is refused `PolicyInvalid`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| TV-0986-32 | Settlement receipt bound to the purchase                    | A receipt whose `ask_id`, `cost`, `cap_root_hash` or `invocation_hash` differs from `purchase.listing_ref`, `purchase.amount_micro_octo_w`, `purchase.buyer_cap_root_hash` or the purchase's `invocation_hash` is refused `SettlementPreconditionFailed`; the separate RFC-0959 v2.0 `SettlementEnvelope` whose `cost`, `chain_id` or `cost_vault_id` differs from `purchase.amount_micro_octo_w`, `purchase.chain_id` or `Some(purchase.buyer_vault_id)` is refused the same way; a missing or legacy `cost_vault_id` or `chain_id` is refused the same way; a tampered `envelope.receipt_id` whose recomputation does not match `purchase.settlement_ref`, a `router_signature` that does not verify over `canonical_ser(envelope)` under `purchase.seller`, a receipt verified through a settlement hash that omits `cost`, a receipt in the landed `quota-router-storage::ask::SettlementReceipt` shape lacking `receipt_id`/envelope, or a receipt in the RFC-0959-v2.8 greenfield `SettlementEvent` shape lacking `receipt_id`/`router_signature` is refused `SettlementPreconditionFailed`; a receipt minted for another purchase of the same listing, buyer, seller, amount and cap root is refused because its `invocation_hash` differs; the matching receipt and envelope checking the cost-bound hash settle                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| TV-0986-33 | Pre-settlement dispute                                      | A dispute filed from `Executing` has `settlement_ref = None`; `Valid` refunds and slashes with no receipt and no replay-index entry; `Invalid` appends one `TransferApplied` with `settlement_ref = None` and records its 32-byte `event_id` in `applied_event_ids`; `Partial` splits with `settlement_ref = None` and records its event id; a second resolution is refused `TransitionNotAllowed`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| TV-0986-34 | Governance action binding and snapshot freshness            | A proof minted for another purchase or action, a non-quorum signer set, a wrong `governance_set_hash` or a signature over another digest is refused `GovernanceProofInvalid`; a `snapshot.block_height > height` or older than `governance_snapshot_max_age_blocks` is refused `GovernanceSnapshotStale`; an off-chain MVE governance action whose `height` is its recorded ledger sequence (no chain block height) is refused `GovernanceSnapshotStale` rather than comparing the sequence with `snapshot.block_height`; the matching proof is accepted                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| TV-0986-35 | Chain scope, zero stake and reason class                    | The same tuple with a different `chain_id` derives a different `purchase_id`; a zero-stake row is refused `SellerStakeInvalid`; an `Automatic` authority refuses `GarbageResponse` at filing and resolution with `ReasonClassNotAllowed`; a `ManualOrGovernance` authority may file and resolve it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| TV-0986-36 | Timeout evidence close bound                                | An `Executing`-origin `Timeout` dispute with `filed_height + ceil_div(evidence_window_secs, block_interval_secs) < execution_deadline_height` has `evidence_close_height = execution_deadline_height`; a resolution attempt before that height is refused `WindowNotClosed`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| TV-0986-37 | Seller stake lock and withdrawal refusal                    | While any purchase for the seller on `chain_id` is in a lock-holding state (`Reserved`, `Executing`, `Settled`, `Auditable` or `Frozen`), a stake withdrawal is refused and the locked row is unchanged; an `Initiated` purchase holds no lock and does not block withdrawal; `Cancelled`, `Expired` or `Released` releases that purchase's lock; with two concurrent lock-holding purchases, terminating one leaves the row locked until the other is terminal; a `Valid` resolution against a zero-stake, slashed-and-banned seller still refunds the buyer and records no further slash; `authority_unavailable_height` stored on the `Dispute` equals the filing-time computation even if policy changes later                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| TV-0986-38 | Correction original-event membership and underflow          | `TransferCorrection.original_event_id` is the 32-byte `transfer_events.event_id`; a correction referencing a `TransferApplied` event not in `purchase.applied_event_ids` (including another purchase's pre-settlement transfer between the same vaults for the same amount) is refused `TransitionNotAllowed`; a correction whose exclusion would drive the credited `to_vault`'s event-log projection negative (RFC-0960-v37 `BalanceUnderflow`) or its available balance negative (§Balance) is refused `InsufficientBalance` with no `TransferCorrected` appended and the original remains unvoided; the `TransferCorrected` row contributes 0 to both its vaults' SUM projection (rows with non-null `corrections` are excluded from the SUM as well as the corrected event named in `corrections`); a concurrent second correction for the same `(chain_id, original_event_id)` loses the `transfer_corrections` primary key `(chain_id, original_event_id)` and is refused `ReplayDetected` with no event appended; the digest encodes `original_event_id` as 32 raw bytes and `governance_set_hash = proof.governance_set_hash = active_set_digest(proof.snapshot)`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |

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
   (`amount_cap`, `hold_window_secs`, `execution_window_secs`,
   `audit_window_secs`, `evidence_window_secs`, `correction_window_secs`,
   `authority_unavailable_secs`, `block_interval_secs`,
   `governance_snapshot_max_age_blocks`, bond/fee and `audit_retention_secs`).
2. **Phase 1 — substrate gates.** Bind cost and identities to the settlement
   hash and pin the RFC-0959 `SettlementReceipt`/envelope verification, landing
   the `SettlementReceiptEnvelope` shape with `receipt_id` and the cost-binding
   settlement-hash preimage and the separate v2.0 `SettlementEnvelope`
   `cost_vault_id`/`chain_id` check; wire the vault/chain and owner check; require the persistent replay store; repair
   `transfer_events` discriminators and uniqueness; add
   `crates/octo-vault/migrations/v016__create_transfer_corrections.sql` for the
   correction uniqueness constraint; add the
   unique constraint on non-null `purchase.settlement_ref` and make
   `Executing → Settled` attachment one transaction; enforce the seller stake
   lock (check 6) in the slashing substrate; reconcile the reservation machines
   and map the reservation-substrate `ReceiptId` carrier to RFC-0959's 32-byte
   `SettlementReceiptId`, state the purchase-to-reservation mapping table, and
   persist reservations. No value moves in this phase.
3. **Phase 2 — holds and release.** Implement the orchestrator, `Purchase`,
   `Dispute`, `AuthorityRef`, identifier derivations, height/deadline fields,
   `applied_event_ids` recording with each transfer append, amount/split
   validation, balance and stake-row checks, hold, release and audit window.
4. **Phase 3 — disputes and slashing.** Add the investigation window, `Partial`
   with strictly positive components, reason classes, evidence commitments,
   `Timeout` filing from `Executing`, `GovernanceActionProof` authority replacement,
   authority resolution and the integer micro-percent chain-scoped slash.
5. **Phase 4 — operations and corrections.** Telemetry, reconciliation, the
   correction-window `TransferCorrected` workflow with `GovernanceActionProof`,
   visibility/access/retention rules, and alerts for frozen purchases, aged
   holds and executions.
6. **Phase 5 — facade entry points.** Expose purchase entry points from the CLI
   and served path only after Phases 1–4 hold; update the deferred missions and
   the RFC-owner decision record.

## Key Files to Modify

| File                                                                        | Change                                                                                                                                                                                                                                                                                                                                                                                          |
| --------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/quota-router-core/src/marketplace/mod.rs`                           | Keep discovery read-only; no custody surface added                                                                                                                                                                                                                                                                                                                                              |
| `crates/quota-router-core/src/marketplace/escrow.rs`                        | Replace or retire the inert escrow as the funds path lands                                                                                                                                                                                                                                                                                                                                      |
| `crates/quota-router-core/src/marketplace/slashing.rs`                      | Supply chain-scoped slash effect inputs; replace the landed `f64` penalty/`ProviderStake.cumulative_loss_pct` arithmetic with the integer micro-percent formula in §Amount and Economic Rules (RFC-0900 §Slash Ledger Substrate); add the seller stake lock and refusal of withdrawal while a lock-holding purchase exists (check 6)                                                            |
| `crates/quota-router-core/src/task_market/`                                 | Reuse the purchase record for task-market settlement                                                                                                                                                                                                                                                                                                                                            |
| `crates/quota-router-sm-engine/src/`                                        | Reconcile the reservation machine with RFC-0014 and RFC-0960                                                                                                                                                                                                                                                                                                                                    |
| `crates/octo-settlement-core/src/reservation.rs`                            | Align the canonical reservation state with RFC-0960 and RFC-0014                                                                                                                                                                                                                                                                                                                                |
| `crates/octo-settlement-core/src/receipt.rs`                                | Reconcile the reservation-substrate `ReceiptId` carrier with RFC-0959's 32-byte `SettlementReceiptId` and the RFC-0014-v2 `u64` pin named in check 5                                                                                                                                                                                                                                            |
| `crates/quota-router-storage/src/settlement_verify.rs` and settlement paths | Wire the settlement preconditions into the live path                                                                                                                                                                                                                                                                                                                                            |
| `crates/octo-vault/migrations/`                                             | Enforce transfer-event invariants (32-byte `event_id`, event-type discriminator, partial unique index on non-null `settlement_ref`), add `v016__create_transfer_corrections.sql` creating the `transfer_corrections` companion table with primary key `(chain_id, original_event_id)`, and persist reservations; add the purchase-store unique constraint on non-null `purchase.settlement_ref` |
| `crates/octo-vault/src/`                                                    | Provide vault, reservation and transfer-event primitives                                                                                                                                                                                                                                                                                                                                        |
| New custody orchestrator module in the quota-router layer                   | Own the purchase lifecycle, hold, settlement, dispute, authority replacement and correction paths                                                                                                                                                                                                                                                                                               |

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

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ------- | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1.0   | 2026-12-21 | Initial Draft: custody boundary, purchase and dispute state machines, ledger invariants, settlement preconditions, authority, amount validation, determinism, security, privacy and implementation phases.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 0.2.0   | 2026-12-21 | Round-1 adversarial review fixes: `Executing → Expired` and `Timeout` dispute path; stored height/deadline fields and formulas; RFC-0960 receipt-consumption supersession recorded in check 5; post-release correction window; atomic terminal resolutions; typed errors; exact purchase/dispute id derivations and duplicate semantics; integer slash formula and rounding; RFC-0968 `GovernanceProof` authority replacement and correction; seller stake-row and buyer balance preconditions; 5-question adversary analysis; mandatory security topics; privacy visibility/access/retention rules; expanded test vectors and token economics reference.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 0.3.0   | 2026-12-21 | Round-2 adversarial review fixes: disjoint window boundaries and expiry precedence; `GovernanceActionProof` with domain-separated action digests and height-based snapshot freshness; settlement receipt bound to the purchase; pre-settlement dispute effects with no receipt; checked `u128` deadlines and `PolicyInvalid`; `chain_id`, vault ids and buyer capability hash recorded on `Purchase`; zero-stake refusal (`SellerStakeInvalid`); `ReasonClassNotAllowed`; exact identifier element encodings and byte-exact vectors; closed-gate list covers settlement/audit transitions; privacy proof-holder access authenticated; corrected adversary rows and authority-abandonment row; dependency and title corrections.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 0.4.0   | 2026-12-21 | Round-3 adversarial review fixes: seller stake lock (`check 6`) and withdrawal refusal with the buyer refund preserved against a zero-stake banned seller; vault ownership bound to buyer/seller; stored `authority_unavailable_height` on `Dispute`; `SettlementReceiptId` pinned to RFC-0959's 32-byte id and reservation-substrate carrier mapping; correction and replacement height/replay binding (`corrected_at_height == height`, `replaced_at_height == height`, no-op replacement, one correction per original event); configured-kind versus stored-kind recheck; replay-index membership refusal on resolution; check 5 closed list includes `Reserved → Executing`, `Executing → Frozen` and `Auditable → Frozen`; correction scoped to applied transfers with wrong-`Valid` residual risk; adversary cost quantification; TV-0986-30 tuple/preimage lengths corrected and TV-0986-37 added; RFC-0009 dependency; version-pin removal.                                                                                                                                                                                                                                                                                                                                                                                                              |
| 0.5.0   | 2026-12-22 | Round-4 adversarial review fixes: settlement receipt attachment replay refusal and single-purchase attachment; authority replacement requires a configured replacement with matching kind; counted seller stake lock released only when no non-terminal purchase remains; `TransferCorrection` records `chain_id`, fields must match the original `TransferApplied` event, and correction voids the original for the balance projection; proof-holder access requires a fresh presenter key-possession challenge; reason-class admissibility checked at dispute filing; vaults must share the OCTO-W `asset_id`; non-null `settlement_ref` uniqueness wording; Authority Actions and minor wording corrections.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 0.6.0   | 2026-12-22 | Round-5 adversarial review fixes: `TransferCorrection.original_event_id` is the 32-byte `transfer_events.event_id` matching RFC-0960-v37 and the landed `v014` schema; `Purchase.applied_event_ids` records each `TransferApplied` event id at append and binds corrections to the owning purchase; correction refuses `InsufficientBalance` when the RFC-0960-v37 correction fold would underflow the credited vault; `Executing → Settled` attachment is one transaction under a purchase-store unique constraint on non-null `settlement_ref`; proof-holder access requires a proof snapshot fresh at the access height, current active-set membership via `lookup_at_snapshot` on the current governance snapshot, the `governance_algorithm_id` signature call and an access audit event/alert; `transfer_correction_digest` pins `governance_set_hash` to `proof.governance_set_hash = active_set_digest(proof.snapshot)`; access verifier role and Authority Actions row; Severity Classification and Multi-Round Review sections; check 5 wording, TV-0986-38 and minor corrections.                                                                                                                                                                                                                                                                     |
| 0.7.0   | 2026-12-22 | Round-6 adversarial review fixes: `record_access_digest` defined and record access requires quorum-3 `GovernanceActionProof` verification over it; `authority_replacement_digest`/`transfer_correction_digest` element sources pinned; window parameters captured at `Initiated` creation and stored on `Purchase`, `reservation_id` optional until `Reserved`, zero `evidence_window_secs`, `authority_unavailable_secs`, `block_interval_secs` or `governance_snapshot_max_age_blocks` refused `PolicyInvalid`, `Initiated` creation step specified; `TransferCorrected` rows excluded from the SUM projection so a correction nets once; `### Decision Table` subheading, RFC-0008 dependency/related reference, relayer and node operator out-of-scope roles; TV-0986-25/27/38 updated.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| 0.8.0   | 2026-12-22 | Round-7 adversarial review fixes: Release step 1 requires `Settled` with zero audit window or `Auditable` at or after `audit_close_height` and `height >= evidence_close_height` for post-dispute release, with replay-refusal precedence pinned; settlement receipt bound to the purchase instance by `invocation_hash` derived from `purchase_id` and envelope `cost_vault_id == Some(purchase.buyer_vault_id)`; `Initiated` creation algorithm and deterministic `Initiated → Expired` at `initiated_deadline_height`, `Initiated` excluded from stake-lock states; zero `hold_window_secs` and `execution_window_secs` refused `PolicyInvalid`; duplicate-dispute precedence before the state trigger; correction unique constraint on `(chain_id, original_event_id)`; RFC-0960-v37 correction-row exclusion stated as an amendment and check 4 gate; caller authentication predicate and IA-11; policy configuration role and IA-12; role-state transitions table; adversary residual wording and Related RFC titles.                                                                                                                                                                                                                                                                                                                                      |
| 0.9.0   | 2026-12-22 | Round-8 adversarial review fixes: check 1 pins the RFC-0959 v2.0 `SettlementReceipt` shape with recomputed `receipt_id` and `router_signature` verification under `purchase.seller`, reconciles the RFC-0959-v2.8 greenfield `SettlementEvent` as a distinct type, and adds RFC-0959-v2.7/v2.8 dependencies; correction uniqueness enforced by the `transfer_corrections` companion table in `crates/octo-vault/migrations/v016__create_transfer_corrections.sql` under check 4, Key Files and Phase 1; caller-DID mismatch refused `UnauthorizedActor` and `Resolution` `authority_id`/`policy_version`/kind mismatch refused `AuthorityMismatch` (`Authority`, `Lifecycle`, error table, TV-0986-7); `amount_cap_micro_octo_w` captured at creation and hold creation re-validates stored fields; `released_height` pinned to the deterministic close height or `resolution.resolved_height`; creation-time duration-quotient/`initiated_deadline_height` representability split from per-transition anchor addition; A12 restated as quorum-3 plus one active presenter; Version History `Status` column dropped, template footer added, RFC-0014 `Frozen` quote corrected, Coverage Table adds `Deployment owner`, `Hosting deployment` and `Event-log projector`, and the round-6 zero-parameter refusal corrected to the four parameters actually refused. |
| 0.10.0  | 2026-12-22 | Round-9 adversarial review fixes: check 1 separates the RFC-0959 `SettlementReceipt` (`receipt_id`, `router_signature`, cost-binding settlement hash) from the RFC-0959 v2.0 `SettlementEnvelope` (`cost_vault_id`, `chain_id`, no signature), names the landed `quota-router-storage::ask` shapes and the cost-omitting hash missions, removes the non-existent `octo-core::settlement` path, and refuses a cost-omitting hash or landed-shape receipt; Hold creation and `Initiated → Reserved` require checks 3–6 (checks 1–2 do not apply without a receipt); a correction on a non-`Released` purchase is refused `TransitionNotAllowed`; `Executing → Settled` caller predicate pinned to `seller identified`; governance snapshot freshness compares chain block heights only (off-chain MVE ledger sequence refused `GovernanceSnapshotStale`); A12 presenter is one of the three proof signers active at the current snapshot; dispute-filing signing requirement split into caller and reason-class refusals; TV-0986-18 original authority refused `UnauthorizedActor` as caller and `AuthorityMismatch` as named resolution; policy parameter lists and the RFC-0959-v2.7 dependency description corrected.                                                                                                                                          |

## Related RFCs

- RFC-0900 — AI Quota Marketplace Protocol
- RFC-0918 — Inference Task Market
- RFC-0959 — Ask Settlement Chain (Independent)
- RFC-0959-v2.7 — SettlementEnvelope burn_event wire form
- RFC-0959-v2.8 — SettlementEvent.cost Dqa Migration + cost_asset_id Audit Invariant
- RFC-0960 — Grand Design — Vaults, Capabilities, Reservations
- RFC-0960-v37 — Vault Balance Projection Substrate (Event-Sourced Balance Computation)
- RFC-0014 — Settlement Substrate
- RFC-0014-v2 — Settlement Substrate Amendment v2
- RFC-0010 — Canonical OctoID Identifier Codec
- RFC-0009 — Identity Evolution: Hierarchical Attenuation + MPC Threshold + Dual-Format Keys
- RFC-0126 — Deterministic Serialization
- RFC-0105 — Deterministic Quant Arithmetic (DQA)
- RFC-0013 — Governance Substrate
- RFC-0968 — Reputation Registry
- RFC-0008 — Deterministic AI Execution Boundary

## Related Use Cases

- [AI Quota Marketplace](../../../docs/use-cases/ai-quota-marketplace.md)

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
8. What values apply to the policy parameters (`amount_cap`,
   `hold_window_secs`, `execution_window_secs`, `audit_window_secs`,
   `evidence_window_secs`, `correction_window_secs`,
   `authority_unavailable_secs`, `block_interval_secs`,
   `governance_snapshot_max_age_blocks` and `audit_retention_secs`)?

---

**Version:** 0.10.0
**Submission Date:** 2026-12-21
**Last Updated:** 2026-12-22

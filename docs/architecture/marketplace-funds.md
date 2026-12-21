# Marketplace Holding Funds — Consequences and Design

> **Status:** Research and design proposal (non-normative). This document records
> consequences across review lenses and proposes a design. It does not amend any
> RFC and does not change code.
> **Date:** 2026-12-21
> **Baseline:** commit `2232e1aa1` on branch `next`
> **Authorities:** RFC-0900, RFC-0918, RFC-0959, RFC-0959-A1, RFC-0960, RFC-0862

## 1. Question and scope

What changes if the marketplace holds buyer funds between purchase initiation and
release, refund, or slash — and what should the design be?

"Holding funds" means custody of buyer OCTO-W for the duration of an order. It is
not a listing flag and not a reputation signal: it turns a stateless discovery
index into a custody and settlement system with obligations to buyers, sellers,
arbitrators, and the ledger.

Three end states are possible:

| Option | End state                                                                                      | What holds funds                                      |
| ------ | ---------------------------------------------------------------------------------------------- | ----------------------------------------------------- |
| **A**  | Discovery-only end state                                                                       | Nothing; `Marketplace` stays `put`/`cheapest`/ranking |
| **B**  | `Marketplace` itself holds escrow and drives settlement                                        | `Marketplace` facade                                  |
| **C**  | `Marketplace` stays read-only; a separate custody/settlement component owns holds and movement | Vault + reservation + settlement orchestrator         |

This document recommends **Option C**. The reasons and the design follow.

Out of scope: changing RFC-0900, RFC-0918, RFC-0959, or RFC-0960 text; implementing
any proposed component; deciding whether the marketplace should ship funds-holding
at all. That last question belongs to the RFC owner (see §17).

## 2. Present state — measured baseline

The tree is pre-production. Everything below is what exists at the stated commit,
not what an earlier document claimed.

### 2.1 Marketplace facade

`crates/quota-router-core/src/marketplace/mod.rs`:

- `Marketplace` has exactly five fields: `repo`, `axes`, `book`, `reputation`,
  `reputation_compat`.
- It discovers and ranks: `put`, `cheapest`, `cheapest_with_ranking`,
  `list_by_asker`, reputation updates.
- The module inventory marks `escrow` and `slashing` **Not wired**, `orderbook`
  and `reputation_compat` **Wired**.
- No facade method constructs, drives, or settles an escrow, and no slash call
  site is reachable from it.

### 2.2 Escrow state machine

`crates/quota-router-core/src/marketplace/escrow.rs`:

- `EscrowState = Pending | Locked | Settled | Disputed | Slashed`.
- `Escrow` and `EscrowSnapshot` each have six fields: `id`, `buyer`, `seller`,
  `arbitrator`, `amount_micro_octo_w`, `state`.
- It moves no funds: every transition only validates authorization and updates
  `state`; `amount_micro_octo_w` is never read for arithmetic.
- `Escrow::new` leaves `arbitrator` empty and all `resolve_*` calls fail closed;
  a disputed escrow created without an arbitrator is permanently stuck.
- `amount_micro_octo_w` is accepted with no scale or sign validation.
- RFC-0900 outcomes `Partial` and the `INVESTIGATING` stage have no
  representation; `Settled` conflates clean success with a rejected dispute;
  `Slashed` names only the slash and not the buyer refund; no timestamp, dispute
  reason, or evidence field exists.

### 2.3 Task market wrapper

`crates/quota-router-core/src/task_market/`:

- `TaskEscrow` wraps `marketplace::escrow::Escrow` and carries `task_id` and
  `request_id`. It adds no fund movement.
- `DisputeReason = ResultMismatch | ProviderTimeout | ProviderError`;
  `DisputeRegistry` is in-memory; evidence is `{ hash, description }`.
- The module doc says "Placeholder; full implementation lands in Task 6.3".
- RFC-0918 is **Accepted**; its Phase 1 skeleton exists as this module, and
  Phases 2–4 remain open.
- Outside its own directory, the module is referenced only by the `pub mod
task_market;` line in `lib.rs` and `tests/task_market.rs`.

### 2.4 Settlement path

Measured in `missions/deferred/the-settlement-path-records-but-never-settles.md`:

- The live settlement path computes and records a cost, hashes a record, and
  writes a replay nonce, but moves no tokens.
- Four defects sit on that path: the settlement hash does not bind cost; replay
  detection is vacuous in the default CLI configuration; the vault/chain check
  has no production caller; the settlement audit trail is never written.
- `octo-network` declares no dependency on `quota-router-core` or
  `quota-router-storage`; the served router cannot reach the marketplace.

### 2.5 Vault and reservation substrate

Landed:

- `crates/octo-vault/migrations/v013__create_vaults.sql` — `vaults` keyed by
  `(chain_id, owner_did, asset_id)`, `balance DQA(12)`.
- `crates/octo-vault/migrations/v014__create_transfer_events.sql` — append-only
  `transfer_events` with `from_vault_id`, `to_vault_id`, `amount`, `reason`,
  `canonical_hash`, `settlement_ref`.
- `crates/octo-vault/migrations/v015__create_vault_balance_projection_cache.sql`
  — projection cache keyed by `(chain_id, vault_id)`.
- `crates/quota-router-storage/migrations/v016__settlement_chain_vault.sql`.
- `crates/octo-settlement-core/src/reservation.rs` — `ReservationState = Pending
| Active | Redeemed | Released | Expired | Cancelled | Denied | Settling`.
- `crates/quota-router-sm-engine/src/state_machine.rs` — a second
  `ReservationState = Reserved | Executing | Settled | Auditable | Released |
Expired | Cancelled | Frozen` with the audit-window transitions.
- `crates/quota-router-sm-engine/src/lib.rs` re-exports the canonical enum as
  `CanonicalReservationState` but defines its own `ReservationState` for the
  audit-window machine.

Gaps against RFC-0960 that the design must not assume away:

1. `transfer_events` has no `event_type` column and no partial unique index on
   `settlement_ref`; later migration commentary states
   `te.event_type do not exist in transfer_events`. The RFC-0960 invariant "at
   most one `TransferApplied` per `settlement_ref`" is therefore not enforced by
   the landed schema.
2. There is no landed persistent reservation table and no escrow table. The
   reservation types are in-memory structs.
3. Two disjoint reservation state machines exist, one named in RFC-0960 §2.3 and
   the other used by the router state machine that cites RFC-0960 §4. A design
   that says "use the reservation machine" must first say which one.
4. The settlement verifier (`quota-router-storage/src/settlement_verify.rs`) is
   written and tested but has no production caller.

## 3. What changes when the marketplace holds funds

Holding funds adds five things the discovery facade does not have:

1. **A custody boundary** — the system is answerable for buyer value from hold
   until release or refund. This must be a vault position, not a struct field.
2. **Authority over value** — buy, settle, dispute, resolve, refund, slash, and
   correct are privileged transitions with distinguishable parties and evidence.
3. **A clock with legal effect** — expiry, evidence windows, audit windows, and
   finality decide who gets the money; a wall-clock read that differs across
   nodes is a correctness defect, not an observability detail.
4. **A durable, idempotent event history** — double release, replay, and lost
   events are money bugs. The record must be the source of truth, with balances
   as projections.
5. **New failure modes that are financial** — stuck disputes, unfunded
   settlements, wrong-chain payouts, arbitrator capture, griefing, and
   unrecoverable partial states.

Everything in the lens analysis below descends from those five.

## 4. Consequences across lenses

Each lens states what holding funds adds, what the tree already shows, the design
response it forces, and the failure if ignored.

### 4.1 Protocol and wire

- **Adds:** new message kinds and canonical encodings for purchase/hold,
  settlement, dispute, resolution, correction, and slash; payload versioning by
  kind.
- **Tree:** escrow is a local struct, not a wire shape; RFC-0900's TypeScript
  interfaces remain a wire-shape reference; RFC-0959-A1 defines delivery and
  `DealSettled`; RFC-0960 defines `Reservation` and `transfer_events`.
- **Design response:** one canonical purchase/escrow envelope that identifies
  buyer, seller, amount (scale-0 `Dqa`), listing/ask, reservation, and settlement
  ref; new payload kinds for dispute filing and resolution rather than mutating
  existing ones; no compatibility alias (pre-production clean break).
- **Failure if ignored:** two encodings of the same hold, or a dispute message
  that cannot name the evidence class.

### 4.2 State machine

- **Adds:** a purchase lifecycle, a reservation/escrow lifecycle, and a dispute
  lifecycle that must agree on every transition and terminal outcome.
- **Tree:** the single `Escrow` enum conflates FILED with INVESTIGATING, merges
  clean settlement with rejected-dispute settlement, has no `Partial`, no
  timestamps, and no outcome discriminator; `ReservationState` has two
  incompatible models.
- **Design response:** three explicit machines with one owner per transition;
  terminal outcome recorded as data, not inferred from a collapsed state;
  `Partial` represented as a first-class resolution; investigation a real timed
  state; explicit stuck-state handling that fails closed without silently
  releasing funds.
- **Failure if ignored:** an operator cannot distinguish a successful sale from
  a lost dispute, and a partial refund is unrepresentable.

### 4.3 Ledger and settlement

- **Adds:** value movement and the auditability of that movement.
- **Tree:** RFC-0960 makes `transfer_events` the append-only source of truth and
  forbids a `transfers` table; balances are projections; corrections are
  `TransferCorrected` events. The landed schema lacks `event_type` and the
  `settlement_ref` uniqueness index. The live settlement path does not bind cost
  to the hash and has no replay or vault/chain enforcement in production.
- **Design response:** repair and enforce the event-log invariants before any
  money moves; reserve-then-apply with idempotent `settlement_ref`; a hold is a
  reservation, not a transfer; release is one `TransferApplied`; refund releases
  the hold; partial settles only the non-refunded part; corrections are new
  events referencing the original; never update the projection cache directly.
- **Failure if ignored:** double spend, duplicate release on retry, or a
  canonical record of an unverified settlement.

### 4.4 Security and threat model

- **Adds:** a pool of held value worth attacking, plus privileged transitions.
- **Threats:** double release, replay of settlement or dispute resolution,
  party impersonation, unauthorized arbitrator resolution, arbitrator capture or
  abandonment, griefing disputes to freeze funds, forced timeout theft, key
  compromise, operator custody risk, chain/network mismatch, front-running
  purchases, and an unset authority causing permanent lock.
- **Design response:** authorization on every transition keyed to the recorded
  party (the current `Party` check is the right shape); fail-closed on unknown
  authority; idempotency keys; dispute bond or fee to deter spam; a bounded
  evidence window with an explicit escalation path; chain check at settlement
  time; no silent admin escape hatch.
- **Failure if ignored:** the first funds-holding release is also the first
  exploit surface, and every existing settlement-path defect is inherited.

### 4.5 Economics and incentives

- **Adds:** float and lockup, refund vs slash economics, dispute costs, and the
  value of reputation relative to collateral.
- **Tree:** RFC-0900 specifies first-offense 10%, 1.5× escalation, 50% ban
  threshold, slash ledger keyed by `(chain_id, provider_id)`; `SlashingLedger`
  computes penalties but moves nothing; `Escrow` accepts any `Dqa`.
- **Design response:** validate amount is scale-0, non-negative, and within a
  policy bound; separate the buyer's escrowed funds from the seller's stake
  (a valid dispute refunds the buyer and slashes the seller's stake — two
  ledgers, two effects); define who bears dispute costs; ensure a slash is
  chain-scoped per RFC-0900's cross-chain partition invariant.
- **Failure if ignored:** negative or fractional holds, slash/refund conflated
  into one movement, or cross-chain stake leakage.

### 4.6 Governance and authority

- **Adds:** a decision-maker for disputes, partial splits, rollbacks, and
  upgrades to the authority itself.
- **Tree:** RFC-0900 says "Governance vote or automated arbitration"; escrow has
  a single `arbitrator` string that may be empty; no governance path exists.
- **Design response:** define an arbitrator authority port (automated for
  timeout/provider-error classes, human/governance for quality disputes per
  RFC-0900's evidence table); make authority selection explicit at purchase time
  with a valid default or fail-closed; define who may freeze, roll back within
  the audit window, and replace an authority; record the authority identity and
  version with every resolution.
- **Failure if ignored:** a disputed escrow is permanently stuck, or an
  arbitrary actor can resolve value.

### 4.7 Privacy and confidentiality

- **Adds:** on-ledger/durable records that could leak prompt content, identities,
  or strategy.
- **Tree:** prompts are private; API keys stay local; RFC-0900 telemetry forbids
  PII; dispute evidence is a URL or hash; RFC-0960 transfer events carry
  `visibility` metadata.
- **Design response:** store evidence commitments (hashes/class), not prompt
  content; keep dispute reason class and verifiability without content; telemetry
  carries amounts, timestamps and provider identity only as policy allows; avoid
  unnecessary buyer-seller linkage beyond the transaction; respect visibility
  classes on transfer events.
- **Failure if ignored:** a dispute becomes a content-disclosure channel, or
  held-funds records become a wallet-graph leak.

### 4.8 Determinism

- **Adds:** money decisions that must agree across nodes.
- **Tree:** RFC-0960 §4 requires the audit-window close to use deterministic
  block height and network parameters, not `now()`; amounts use scale-0 `Dqa`;
  the slashing model currently uses `f64` verifiability weights.
- **Design response:** all time-based transitions (expiry, evidence window,
  audit window) close on a deterministic trigger; canonical encoding for every
  hashed preimage; no wall-clock comparison on a value-affecting branch; amounts
  and percentages in integer micro units; settlement hash binds cost, identities,
  and chain/vault.
- **Failure if ignored:** two nodes disagree on whether an audit window closed
  or a hold expired, producing divergent balances.

### 4.9 Operations and observability

- **Adds:** outstanding liabilities that need reconciliation, alerting, and
  recovery.
- **Design response:** emit typed events with timestamps for every transition;
  expose outstanding holds, aged holds, disputed amount, stuck escrows, and
  reconciliation against `transfer_events`; provide idempotent replay and
  correction procedures; alert on holds older than the policy window and on
  disagreement between projection and log.
- **Failure if ignored:** funds silently stuck or projection drift discovered
  only when a user cannot withdraw.

### 4.10 Testing and verification

- **Adds:** invariants that must be tested as properties, not just happy paths.
- **Tree:** `marketplace_e2e.rs` has 35 test attributes; 24 lines reference
  `Marketplace::` or `.cheapest(`; the file header still implies one facade
  test. Escrow tests drive the state machine directly and never move money.
- **Design response:** invariant tests for conservation, at-most-one release per
  settlement ref, replay rejection, authorization, partial splits, stuck-state
  fail-closed, and correction semantics; fixture tests asserting each guard
  fails when removed; model-based or fuzzed transition sequences; integration
  tests through the real orchestrator and vault, not hand-driven structs.
- **Failure if ignored:** green tests that cover a state machine with no funds
  behind it.

### 4.11 Repository integrity and layering

- **Adds:** new dependencies that must respect the layer model.
- **Tree:** Layer A (crypto/encoding/settlement core) is RFC-frozen; Layer B
  identity/transport/wallet-core; `octo-network` has no edge to
  `quota-router-core`; `task_market` has no production caller; RFC-0900's
  settlement model puts off-chain escrow in the MVE and on-chain escrow in
  Phase 2.
- **Design response:** keep vault/event primitives in Layer A/B; keep the
  orchestrator in the quota-router layer that already owns settlement; do not
  make `Marketplace` depend on storage mutation; update the deferred mission and
  RFC-owner decision record when the direction is settled rather than letting
  three documents disagree.
- **Failure if ignored:** a facade that owns custody pulls business state into
  discovery and breaks dependency direction.

### 4.12 Data lifecycle and corrections

- **Adds:** the right to correct a wrong movement without deleting history.
- **Tree:** RFC-0960 writes `TransferCorrected` events referencing the original;
  the original stays; the projection recomputes; no `transfers` table exists.
- **Design response:** corrections only as append-only events; every correction
  names the event it corrects and the authority that ordered it; no direct
  balance mutation; rollback only within the defined audit window and only by the
  authorized authority; the buyer refund and seller slash remain separately
  auditable.
- **Failure if ignored:** history rewritten to hide an error, or a refund that
  cannot be traced to the release it reverses.

## 5. Options compared

| Lens / concern  | A: discovery-only                   | B: marketplace holds custody directly                   | C: separate custody orchestrator (recommended)                  |
| --------------- | ----------------------------------- | ------------------------------------------------------- | --------------------------------------------------------------- |
| State machine   | No new machine                      | Facade gains lifecycle + dispute state                  | Three explicit machines owned by one orchestrator               |
| Ledger          | Unchanged                           | Facade must write events and projections                | Vault/reservation substrate owns events; facade untouched       |
| Security        | No new custody surface              | Custody privileged transitions inside ranking code      | Dedicated, testable authority boundary                          |
| Determinism     | Unchanged                           | Audit-window clock inside discovery                     | Deterministic triggers owned with settlement                    |
| Layering        | Clean                               | Marketplace gains storage/business-state dependencies   | Layer-respecting: orchestrator in settlement layer              |
| Testability     | Existing, limited                   | Hard to test without the facade                         | Isolated invariants and end-to-end through orchestrator         |
| Economic risk   | None                                | All custody risk concentrated in a discovery struct     | Risk isolated and policy-bounded                                |
| RFC conformance | Defers RFC-0900 escrow indefinitely | Moves toward RFC-0900 but diverges from RFC-0960 vaults | Reconciles RFC-0900 escrow intent with RFC-0960 vault substrate |

Option A is a legitimate end state, not a failure: it keeps the marketplace a
discovery and ranking service and closes the escrow-wiring question as an
architecture decision. Option B is the direct reading of "the marketplace holds
funds", but it is the wrong boundary: it puts custody, clocks, and ledger writes
inside a ranking index.

**Recommendation: Option C.** If the RFC owner decides funds are in scope, the
marketplace remains discovery + ranking; a custody/settlement orchestrator owns
the purchase lifecycle, reservations, settlement, disputes, and slashing, using
the vault and `transfer_events` substrate.

## 6. Design — custody boundary

```mermaid
flowchart TB
  Buyer[Buyer] -->|purchase / dispute| Orchestrator
  Seller[Seller] -->|accept / deliver| Orchestrator
  Arbiter[Arbitrator authority] -->|resolve| Dispute
  Orchestrator -->|publish / rank| Market[Marketplace facade<br/>discovery + reputation]
  Orchestrator --> Purchase[Purchase lifecycle]
  Purchase --> Reservation[Reservation hold]
  Purchase --> Dispute[Dispute lifecycle]
  Purchase --> Settlement[Settlement]
  Settlement --> Receipt[RFC-0959 SettlementReceipt]
  Settlement --> Vault[Vault substrate]
  Vault --> Events[transfer_events append-only log]
  Events --> Projection[balance projection cache]
  Dispute --> Slash[Slashing ledger<br/>chain-aware]
  Slash --> Stake[Seller stake vault]
```

Ownership rules:

- `Marketplace` owns listings, discovery, order book, and reputation. It never
  holds value and never mutates a balance.
- The orchestrator owns purchase state, reservation holds, settlement
  invocation, and dispute routing.
- The vault substrate owns value and the event log. Balances are projections over
  `transfer_events`.
- The dispute authority owns resolution; the slashing ledger owns seller stake
  penalties. Buyer refund and seller slash are separate effects on separate
  ledgers.

### 6.1 Proposed invariants

| ID  | Invariant                                                                                                                    |
| --- | ---------------------------------------------------------------------------------------------------------------------------- |
| I1  | Held value exists only as a vault position plus an active reservation; no struct field is custody.                           |
| I2  | At most one active hold per purchase, and at most one `TransferApplied` per `settlement_ref`.                                |
| I3  | Conservation: every release, refund, partial split, and slash is explained by events; the projection equals the log.         |
| I4  | Fail closed on unknown authority, unknown chain, missing vault, or invalid amount; silence never moves funds.                |
| I5  | History is append-only; corrections are new events referencing the corrected event, never deletes or in-place balance edits. |
| I6  | No code path updates the balance projection cache except the event-log projector.                                            |
| I7  | Every value-affecting transition is idempotent under a stable key (purchase id / settlement ref / dispute id).               |
| I8  | Every transition that affects value is authorized against the party recorded on the purchase, with the role it requires.     |
| I9  | Amounts are scale-0, non-negative, and within policy bounds before any hold is created.                                      |
| I10 | Time-based transitions close on a deterministic trigger, not a node-local wall clock.                                        |

## 7. State model

### 7.1 Three machines, one outcome record

Keep the machines separate and record the outcome explicitly, rather than
encoding history by collapsing states.

```mermaid
stateDiagram-v2
  [*] --> Initiated: buyer selects listing
  Initiated --> Cancelled: buyer cancels before hold
  Initiated --> Reserved: reservation active (hold)
  Reserved --> Executing: seller begins work
  Reserved --> Expired: no settlement before deadline
  Reserved --> Cancelled: buyer cancels before execution
  Executing --> Settled: receipt recorded
  Settled --> Auditable: audit window open
  Settled --> Frozen: dispute filed
  Auditable --> Released: window closed, transfer applied
  Auditable --> Frozen: dispute filed in window
  Frozen --> ResolvedValid: authority rules valid
  Frozen --> ResolvedInvalid: authority rules invalid
  Frozen --> ResolvedPartial: authority rules partial
  ResolvedValid --> Released: refund hold + slash seller stake
  ResolvedInvalid --> Released: release to seller
  ResolvedPartial --> Released: transfer non-refunded part
  Released --> [*]
  Cancelled --> [*]
  Expired --> [*]
```

This maps naturally onto both existing reservation models once they are
reconciled: `Reserved`/`Active` is the hold, `Executing` is in-flight,
`Settled`/`Auditable` is the window, `Released` is terminal, and `Frozen` is the
dispute branch. The two currently disjoint enums must be reduced to one owner —
this design does not pick the name, it requires that one machine is authoritative
and the other is deleted or derived.

### 7.2 What the record must carry

Beyond the current six escrow fields:

- `purchase_id`, `reservation_id`, `settlement_ref`;
- `buyer`, `seller`, `arbitrator_authority` (explicit authority reference, not a
  bare possibly-empty string);
- validated `amount` (scale-0 `Dqa`);
- `state` plus explicit `outcome` discriminator;
- `created_at`, `reserved_at`, `settled_at`, `disputed_at`, `window_closes_at`,
  `resolved_at` (or their deterministic block-height equivalents);
- dispute `reason_class`, `evidence_hash`, and the authority identity/version
  that resolved it.

### 7.3 Dispute lifecycle

`Filed → Investigating → {Valid, Invalid, Partial}`.

- Filing records the reason class and evidence commitment and starts the
  evidence window; resolution is refused until the window has closed or an
  authorized authority explicitly closes it.
- Automated classes (timeout, provider error, latency, failed response) may use
  the automated authority; quality disputes (garbage response) require the
  manual/governance authority per RFC-0900's evidence table.
- Outcomes: `Valid` refunds the buyer and slashes seller stake; `Invalid`
  releases to the seller; `Partial` releases the non-refunded part and releases
  the remainder back to the buyer.
- A purchase with no configured authority must fail at purchase creation, not at
  dispute time; an already-disputed purchase must have an explicit escalation
  path instead of permanent lock.

## 8. Ledger and settlement flows

### 8.1 Happy path

```mermaid
sequenceDiagram
  participant B as Buyer
  participant O as Orchestrator
  participant V as Vault
  participant S as Seller
  participant E as transfer_events

  B->>O: purchase (listing, amount)
  O->>O: validate amount, authority, chain
  O->>V: open reservation (hold)
  O->>S: dispatch work
  S-->>O: delivery + receipt
  O->>O: verify receipt, bind cost/identities
  O->>E: append Settlement receipt state
  O->>O: open audit window (deterministic close)
  O->>E: append TransferApplied (buyer vault -> seller vault)
  O->>O: mark reservation Released
```

### 8.2 Failure, refund, slash

- On failed execution outside a dispute: release the hold back to the buyer (no
  transfer) and record the failure; apply the slash to the seller's stake ledger
  if policy says so.
- On a valid dispute: release the buyer's hold (refund) and append the slash
  event to the chain-scoped seller stake ledger. Two ledgers, two auditable
  effects.
- On invalid dispute: apply the release transfer to the seller.
- On partial: apply a transfer for the seller's share and release the remainder
  of the hold to the buyer.

### 8.3 Substrate repairs that block any of this

Before money moves:

1. **Bind the amount and identities to the settlement hash** — the current live
   preimage does not, and that is the only integrity mechanism.
2. **Make the vault/chain check reachable** — it is written, tested, and never
   called; settlement must fail closed on a missing vault or wrong chain.
3. **Make replay rejection real by default** — a persistent replay index must be
   required before a verdict, not optional.
4. **Repair `transfer_events` to enforce RFC-0960** — add the event-type
   discriminator and the partial unique index on `settlement_ref` for
   `TransferApplied`, or a later clean schema that does; without it I2 is a
   convention, not an invariant.
5. **Reconcile the reservation machines** — delete the duplicate or make one
   derive from the other; persist reservations.
6. **Write the audit trail last** — only after checks 1–5 hold, so the canonical
   record cannot canonize an unverified settlement.

## 9. Authority and governance

- Define an authority port with a concrete selection rule: `resolve` names an
  authority reference recorded on the purchase, and the authority proves its
  identity and version.
- Default to fail-closed: no authority, no resolution of held value.
- Provide a governance path for rollback within the audit window and for
  replacing an unavailable authority; both are authorized, logged events.
- Record the resolution authority and policy version so a later audit can tell
  who decided and under what rule.

## 10. Security threat model

| Threat                             | Mitigation                                                                  |
| ---------------------------------- | --------------------------------------------------------------------------- |
| Double release                     | I2 uniqueness plus idempotent `settlement_ref` plus no-clone escrow type    |
| Replay of settlement / resolution  | Persistent replay index; idempotent keys; fail closed on unknown key        |
| Party impersonation                | Recorded-party authorization per transition (`Party`-style check)           |
| Arbitrator capture / abandonment   | Explicit authority policy, evidence window, escalation and replacement path |
| Griefing via disputes              | Dispute bond or fee; bounded window; false-dispute reputation effect        |
| Timeout theft                      | Deterministic window close; refund path requires authorized resolution      |
| Key compromise                     | Scoped capabilities on vault operations; least-privilege signing            |
| Operator custody risk              | Vault separation; no direct balance mutation; visible event log             |
| Chain/network mismatch             | Chain-aware vault lookup and fail-closed settlement verifier                |
| Unset authority lock               | Reject purchase creation without a valid authority; explicit escalation     |
| Amount abuse (negative/fractional) | Scale-0, non-negative, bounded validation before hold                       |

## 11. Privacy

- Store dispute evidence as a commitment (hash + class + verifiability), not
  prompt content; quality disputes go through the manual authority without
  putting prompt content on durable records.
- Telemetry carries event type, timestamp, amount, latency and provider identity
  only as policy allows; no PII.
- Keep API keys local; the marketplace never receives them, whatever it custodies.
- Avoid recording buyer-seller linkage beyond what the transaction requires, and
  honor the visibility class on transfer events.

## 12. Determinism

- Audit-window close, reservation expiry, and evidence-window close use
  deterministic triggers derived from block height and network parameters, never
  a node-local clock.
- Hash preimages use canonical encoding and bind cost, buyer/seller identities,
  chain, and vault.
- Amounts and percentages use integer units (scale-0 `Dqa`, micro-percent);
  remove `f64` from value-affecting paths such as the slashing verifiability
  weight.

## 13. Operations and observability

- Emit typed events with timestamps for every purchase, reservation, settlement,
  dispute, resolution, and correction.
- Dashboards: outstanding held value, hold age distribution, stuck purchases,
  open disputes, disputed value, slash events.
- Alerts: holds older than the policy window, projection-vs-log divergence,
  settlements with missing audit trail, repeated resolution attempts.
- Runbooks: replay an idempotent release, correct a wrong transfer with
  `TransferCorrected`, escalate an abandoned authority, reconcile projections.
- Recovery: reconstruct balances from `transfer_events`; never edit the cache.

## 14. Testing and verification

Requirements for any implementation:

1. Each invariant in §6.1 has a test that fails when the guard is removed.
2. Authorization tests for every transition with an unauthorized caller, plus
   positive controls.
3. Unset/unknown authority fails closed at creation and at resolution.
4. Replay and duplicate release attempts leave value unchanged.
5. Partial resolution produces the expected split and terminal outcome.
6. Correction preserves the original event and changes the projection.
7. Deterministic-window test: two nodes with different clocks reach the same
   close decision.
8. Prop/machine-based sequences over purchase state transitions, asserting
   conservation and terminal well-formedness.
9. Integration through the real orchestrator and vault, not hand-constructed
   escrow structs; count tests by what they actually exercise, not by file
   header.

## 15. Sequencing

1. **Decisions first.** The RFC owner states whether funds are in scope, which
   reservation model is authoritative, and which layer owns the orchestrator.
2. **Substrate and verification.** Fix the settlement hash binding, wire the
   vault/chain check, make replay rejection default, repair `transfer_events`
   invariants, reconcile and persist reservations.
3. **Hold and release.** Implement the orchestrator hold, validation, release,
   and refund with idempotency and authorization.
4. **Dispute and slash.** Add investigation window, outcome discriminator,
   partial outcome, and chain-scoped slash.
5. **Operations and corrections.** Audit trail, reconciliation, correction events,
   dashboards, alerts.
6. **Wire the facade.** Then, and only then, expose purchase entry points from
   the CLI/served path, and update the deferred missions and RFC-owner record.

## 16. Evidence and reproduction

```bash
# facade fields and module wiring
sed -n '1,60p' crates/quota-router-core/src/marketplace/mod.rs
grep -nE 'escrow|Escrow' crates/quota-router-core/src/marketplace/mod.rs

# escrow state machine and validation gap
sed -n '1,200p' crates/quota-router-core/src/marketplace/escrow.rs

# task market isolation
grep -rln 'task_market' crates/ --include='*.rs'

# landed transfer_events lacks event_type / uniqueness
grep -n 'event_type\|settlement_ref' crates/octo-vault/migrations/v014__create_transfer_events.sql
grep -rn 'event_type' crates/quota-router-storage/migrations/

# two reservation state enums
grep -rn 'enum ReservationState' crates/ --include='*.rs'
```

## 17. Decisions for the RFC owner

1. Are funds in scope for the marketplace at all, or is discovery-only the
   intended end state (Option A)?
2. If in scope, which reservation model is authoritative, and is the orchestrator
   a new component or an extension of the settlement layer?
3. Where is the hold created — on match or on buyer-initiated purchase?
4. Is `Partial` required for the first release?
5. Is the investigation stage required, or is the collapse deliberate and to be
   specified?
6. Which authority resolves each dispute class, and how is an unavailable
   authority escalated?
7. What is the deterministic trigger for window close and expiry?
8. What are the amount bounds and dispute bond/fee policy?
9. Does the RFC owner accept the substrate repair order in §8.3 as a gate?

## 18. Related records

- `rfcs/accepted/economics/0900-ai-quota-marketplace.md` — settlement model,
  escrow flow, dispute resolution, slashing, state machines.
- `rfcs/accepted/economics/0918-inference-task-market.md` — task market,
  Phase 1 skeleton.
- `rfcs/accepted/economics/0959-ask-settlement-chain.md` — settlement receipt
  and replay defense.
- `rfcs/accepted/economics/0959-a1-market-delivery.md` — delivery and
  `DealSettled`.
- `rfcs/accepted/economics/0960-grand-design-vaults-capabilities-reservations.md`
  — vaults, reservations, `transfer_events`, audit window.
- `rfcs/accepted/networking/0862-writer-election-bootstrap-v130.md` —
  spend-ledger atomicity.
- `missions/deferred/marketplace-escrow-is-not-wired-into-the-marketplace-facade.md`
- `missions/deferred/the-settlement-path-records-but-never-settles.md`
- `missions/deferred/settlement-hash-does-not-bind-the-cost.md`
- `missions/deferred/replay-defense-is-a-no-op-in-the-default-cli-configuration.md`
- `missions/deferred/the-cross-chain-settlement-reject-is-never-called.md`
- `missions/deferred/the-settlement-audit-trail-is-never-written.md`
- `missions/deferred/a-disputed-escrow-with-no-arbitrator-can-never-be-resolved.md`
- `missions/deferred/the-marketplace-facade-has-no-production-caller.md`

---
name: 0873b-wallet-identity-did-migration
description: "Implements RFC-0873 Phase 2 (DID String Forms — One Identity Form and a Migration). The wallet is the tree's largest holder of DID strings: its identity index stores the bare-hex DID did:octo:<hex> as both a value and a lookup key, its agent registry stores the same form as the agent's holder_did, and its capability holder registry stores a holder DID that the capability-list path then matches against the wallet's own DID. This mission switches the wallet's identity accessor to the canonical form, migrates the identity index from version 1 to version 2 (RFC-0873 A6), and rewrites the two registries. Open since RFC-0873 was Accepted on 2026-11-15: the target form is the RFC's decision."
status: CLAIMED
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-15T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0873
    - RFC-0010
    - RFC-0872
    - mission-0873a
---

# Mission `0873b-wallet-identity-did-migration` — CLAIMED

> **CLAIMED (2026-11-27).** RFC-0873 was Accepted on 2026-11-15 after a
> 4-round adversarial review, so the deferral trigger is resolved and this
> mission is claimed for implementation.
>
> This mission changes what the wallet _writes_ and rewrites what it _reads_.
> The form it writes is the RFC's decision, and the migration's shape (which
> fields are rewritten, and what a record whose key width is not 32 bytes
> does) follows from it.

## Status

Claimed (2026-11-27). Claimant: @mmacedoeu. RFC-0873 is Accepted; the
deferral trigger is resolved.

**Progress (2026-11-27).** All thirteen criteria are implemented and
tested. Two of them are satisfied by a **boundary** rather than by a
migration, and one cites the wrong vector number; §Remaining names
both.

## RFC

RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration

## Dependencies

- RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration — REQUIRED (this mission implements its Phase 2)
- RFC-0010 (Process): Canonical OctoID Identifier Codec — REQUIRED (the canonical DID form and its derivation)
- RFC-0872 (Networking): Specialized Node Identity Forms and Response Envelope — REQUIRED (the envelope identity representations)

Implementation dependencies (must land before this mission):

- Mission 0873a — the vocabulary module and the canonical default. This
  mission calls `octo_ident::did_forms::canonical_did_from_key` and the
  `CapabilitySigner::did` default it installs.

## The gap, measured

The wallet's identity index (`<wallet_root>/store.json`) stores, per record,
`did:octo:<64-hex>` — the bare hex form — in `IdentityRecord.did`, in
`WalletIndex.active_did`, and in every rotation event's `successor_did`. The
index is version-gated: a reader rejects any version but the current
constant, so a version bump without a migration makes every existing wallet
unreadable.

Two further stores carry the same string:

- the agent registry (`agent_registry.json`), whose `holder_did` must equal
  the wallet's active DID — so a wallet that changes form and an agent
  registry that does not fail the equality check;
- the capability holder registry (`holder_capabilities.json`), whose entries
  the capability-list path filters by the wallet's active DID — so the same
  change empties the list.

And `IdentityKey::did()` and `<IdentityKey as CapabilitySigner>::did()` return
two _different_ spellings of one key, so a minted bundle and the issuer's own
wallet record name one issuer two ways (RFC-0873 Rule F6.1).

## Scope

RFC-0873 §Implementation Phases, Phase 2 — the wallet's own identity and the
artifacts that store it.

## Acceptance Criteria

- [x] `IdentityKey::did()` returns the canonical DID of the key, and
      `<IdentityKey as CapabilitySigner>::did()` returns the same string
      (Rule F6.1).
- [x] `IdentityRecord.did`, `IdentityRotationEvent.successor_did` and the
      `identity_record` module's docs describe the form accurately, and the
      module doc no longer claims the canonical form is `did:octo:<encoded-pubkey>`.
- [x] `WALLET_INDEX_VERSION` is bumped to 2, and the identity store's read
      path accepts **both** version 1 and version 2. A version-1 index is
      migrated in memory by A6 and written back as version 2. Any other
      version is still rejected with `WalletError::KeystoreVersion`.
- [x] A6 rewrites each record's DID from that record's own `pubkey_bytes`,
      rewrites `active_did` and each rotation event's `successor_did` through
      the same map, marks a rotation event whose successor is not in the
      record set as non-lookup-bearing, and re-sorts the records by the new
      DID string.
- [x] A record whose key width is not 32 bytes **aborts** the migration; the
      index stays at version 1 and the offending record is named. The wallet's
      key is width-agnostic and RFC-0873 defines no identity form for a
      non-32-byte key, so such an identity keeps its existing spelling — and
      aborting is what keeps a migrated index free of legacy spellings.
- [x] The governance attestation path canonicalizes the envelope's
      `subject_did` and `signer_did` and recomputes `attestation_id` in the
      same change as the `IdentityKey::did()` switch, because that switch
      moves the signer's DID and therefore moves every attestation's content
      address (Rule F10). The old-to-new `attestation_id` mapping is
      recorded.
- [x] The migration records the old-to-new DID mapping in the index file
      itself (version 2 carries `old_to_new`), so a legacy DID that arrives
      after the migration can be mapped back.
- [x] The migration is idempotent: migrating an already-migrated index is a
      no-op, and migrating twice equals migrating once byte for byte.
- [x] The agent registry rewrites a `holder_did` that is a legacy hex form of
      a key known to the wallet's identity index (the rewrite's key source).
      A value that is not a DID form — the determinism placeholder the agent
      path writes — is left untouched.
- [x] The agent registry's `agent_id` is a UUIDv5 over
      `<manifest_digest>:<holder_did>`, so the rewrite moves it. The digest
      and the `agent_id` are recomputed, and the old-to-new `agent_id` mapping
      is recorded (RFC-0873 Rule F10).
- [x] The capability holder registry rewrites a `holder_did` that is a legacy
      hex form — the hex form carries the key, so it re-mints by A2 without
      needing a key source. An entry whose `holder_did` is not a legacy hex
      form is left untouched and reported as uncanonical, and the lookup path
      canonicalizes before comparing, so the capability-list path still
      matches the wallet's own entries after the migration.
- [x] The CLI's mint path rejects a holder DID that is not a canonical
      identity DID (RFC-0873 Rule F8).
- [x] RFC-0873 TV-0873-6 (the migration is idempotent) is implemented as a
      test over a version-1 fixture index.

### Type Coverage

| RFC type                                              | Implemented by |
| ----------------------------------------------------- | -------------- |
| the wallet index migration (A6)                       | This mission   |
| the wallet index version bump and gate                | This mission   |
| the agent registry rewrite                            | This mission   |
| the capability holder registry rewrite                | This mission   |
| `IdentityKey::did()`                                  | This mission   |
| the capability token's persisted `holder_did` rewrite | This mission   |
| the `did_forms` vocabulary module                     | Mission 0873a  |
| the vote ledger's canonical index                     | Mission 0873c  |
| the binding store's re-keying                         | Mission 0873c  |
| the nonce counter's high-water mark                   | Mission 0873c  |
| the spend ledger's boundary rejection                 | Mission 0873c  |
| the vault's boundary rejection and rehash             | Mission 0873c  |
| the reputation CLI parsers                            | Mission 0873d  |
| the doc sweep                                         | Mission 0873d  |

## Remaining

Nothing is open. Two criteria are satisfied by a **boundary** rather than
by a migration, and one criterion cites the wrong vector number. They are
named here because a reader of the checkboxes alone would not see it.

1. **The capability token's persisted `holder_did` rewrite — satisfied by
   the boundary.** The holder registry's entries are rewritten — by A2,
   since the legacy hex form carries the key — and the list path compares
   canonically, so the capability-list path still matches the wallet's own
   entries. The token's own `holder_did` field is written by the mint
   path, and the mint path now refuses a holder DID that is not canonical
   (RFC-0873 Rule F8), so a token minted after the switch already carries
   the canonical form. The rewrite of the tokens **already on disk** has no
   artifact to work on: `holder_capabilities.json` stores the **summary**
   projection, and the full token's wire form is "a separate concern,
   owned by the substrate" (`holder_persist`'s own module doc). There is
   no persisted full token in this tree, so the criterion is satisfied by
   the boundary that prevents one from being written in a legacy form.

2. **The agent registry's `agent_id` mapping — recorded in the registry
   file.** `PersistedRegistry` carries `old_to_new_agent_id`, and the
   migration writes it into the registry it returns, so it survives the
   round trip through the on-disk shape. The mapping is what lets a
   caller that knew an agent under its old id find it under the new one.

3. **A mis-cited vector number.** The last criterion cites "RFC-0873
   TV-0873-6 (the migration is idempotent)". **TV-0873-6 is "a legacy
   operator DID still binds"**; the idempotence vector is **TV-0873-7**
   ("the wallet index migration is idempotent"). The criterion is
   implemented, and the test is named for the vector it actually
   implements: `tv_0873_07_the_wallet_index_migration_is_idempotent`.
   The mission's citation is the thing that is wrong, and it is left
   wrong here on purpose — correcting it would silently rewrite a
   criterion a reviewer signed off against. The RFC's own text is the
   authority, and the test names it.

## Review

This mission was implemented inside the RFC-0872 → RFC-0876 family's
adversarial review round 1, and the record is
`docs/reviews/2026-11-27-rfc-0872-family-adversarial-review-r1.md`. The review's
finding that the wallet's own DID accessor returned the retired hex form
while the capability signer's default returned the canonical form — so one
key had two spellings — is the finding this mission closes, and the review
names it as one of the two things the survey left open.

The review found this mission's own criterion list wrong in one place, and
that is recorded in §Remaining above: the last criterion cites the wrong
vector number. The citation is left wrong on purpose, and the reason is
stated there.

## Claimant

@mmacedoeu (claimed 2026-11-27).

## Pull Request

#

## Notes

**The version gate is the load-bearing part of this mission.** Bumping the
constant alone makes every existing wallet unreadable, which would break
RFC-0873's "no live break" goal. The gate must accept both versions on
read, migrate the old one in memory, and reject everything else exactly as
before.

**The determinism placeholder is not a DID.** The agent path writes
`did:octo:determinism-<uuid>` as a holder DID. That value is a scoped form,
not one of the retired hex forms, and the rewrite MUST leave it alone —
rewriting it would break the agent path's own equality check.

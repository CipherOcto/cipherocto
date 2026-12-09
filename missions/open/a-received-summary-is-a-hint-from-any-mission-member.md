---
name: a-received-summary-is-a-hint-from-any-mission-member
description: "SyncSummary carries a keyed hash and a verify_hmac that says callers must invoke it before accepting a SummaryResponse, and no caller does. The key it is computed under is the mission-wide transport key with the sender's node id appended as data, so any member of the mission can produce a summary that verifies for any node. Until a receive path verifies and the MAC binds the sender, a summary is an unauthenticated claim from a peer that is already inside the mission."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0853
    - RFC-0862
---

# Mission `a-received-summary-is-a-hint-from-any-mission-member` v1.0

## Status

Open. Found while closing mission `0977c`'s blocking dependency C4, which the
staleness gate could not close on its own: the gate struck the summary from its
sources rather than trust a claim it cannot authenticate.

## The finding

Two separate defects, and either alone is enough to make a summary
untrustworthy.

**1. Nothing verifies a received summary.** `SyncSummary::verify_hmac` exists in
`octo-sync/src/summary.rs`, and its own doc says: "Callers must invoke this
before accepting a `SummaryResponse`." No caller does. Every call site of
`verify_hmac` in `octo-sync` is inside the module's `#[cfg(test)] mod tests`.
The failure it exists to detect — `SyncError::FakeSummary`, slash code
`0x0021` — is therefore unreachable from any receive path: `slash.rs` maps it,
`octo-network`'s slash bridge has a test that transcodes it, and no production
code path can produce it.

**2. The MAC binds the mission, not the sender.** The summary's keyed hash is
`BLAKE3::new_keyed(transport_key).update(body).update(node_id)`, and
`transport_key` is derived from the **mission root key** and the mission id
alone — `MissionKeyRing::derive(mission_root_key, mission_id)`. The `node_id`
is appended as **data**, not mixed into the key. So every member of a mission
holds the same `transport_key`, and a member can compute a hash that verifies
for any other member's `node_id`.

The MAC is therefore a boundary against **outsiders** and nothing more. It
cannot distinguish one mission member from another, which is the distinction a
summary needs: a summary is a peer's claim about what it holds and where the
writer is, and the whole point of authenticating it is to know **who** is
claiming.

## Why it matters beyond the summary itself

The staleness gate compares what this node holds against where the writer says
it is, and the summary is one of the two places a watermark can come from. A
watermark that any mission member can forge is a watermark that can make a
behind node look level — a promotion, which is the failure the gate exists to
prevent. That is why mission `0977c` records the summary as struck from the
gate's sources rather than blocked: a source the gate does not use cannot make
it wrong, and the reason it is not used belongs here.

The same `transport_key` is also what `SyncSessionManager` installs as the
adapter's **entry-integrity key**, so the blast radius of the key's shape is
wider than the summary. This mission does not propose changing that; it records
the fact so a change is not made blind.

## Scope

1. **Bind the sender.** A summary's MAC must be keyed by material that only the
   sender holds — a per-node key derived from the mission root key **and** the
   sender's node id, so a peer cannot compute another node's MAC. This is a
   key-derivation change under RFC-0853's mission key hierarchy, and it changes
   what is on the wire in the sense that matters: a peer implementing the old
   construction will no longer verify. The tree is pre-production, so this is a
   clean break with no compatibility window.
2. **Verify on the receive path.** `verify_hmac` must be called where a
   `SummaryResponse` is accepted, and a failure must be the refusal it names:
   `SyncError::FakeSummary`, slashable as `0x0021`. A verifier that exists and
   is never called is not a verifier.
3. **Decide what a verified summary is still not.** Even authenticated, a
   summary is the sender's claim about itself. A node that records an
   advertisement from it must still apply the admissibility rules the gate
   already applies to a chunk — the sender is the writer, the epoch is real, and
   the flag claims the writer's own tip — or a writer can promote itself.

## Acceptance criteria

- A `SummaryResponse` that does not verify is refused at the receive path, and
  the refusal is `SyncError::FakeSummary`.
- A member of the mission cannot produce a summary that verifies for another
  member's node id.
- No code path accepts a summary it has not verified, and the doc comment that
  says callers must verify is either true or removed.

## Why this is filed rather than attempted

Both halves are correct as changes and both are outside a mission-sized change
to the gate. The key derivation is RFC-0853's, and the tree has already had one
defect in exactly this area — the key ring was not the KDF its own spec named,
and every derived key differed from the normative one. A second change to the
same derivation should go through the RFC that owns it rather than through a
gate mission that happens to need it.

## What blocks this mission, measured (2026-12-09)

A survey of the tree as it stands. **No criterion below is landed, and none can
be landed by an agent.** The criteria applied, so the decision can be re-checked:

1. **Authority.** A change that alters a normative RFC construction, or a
   Class-A wire field, or that waits on a decision an RFC records as open, is
   outside agent authority (BLUEPRINT §Agent Participation Model).
2. **Evidence.** Every claim names a symbol or a section. A claim that cannot be
   checked is recorded as unverified rather than asserted.
3. **Safety.** A refusal may land only when the identity it binds to exists at
   the refusal site **and** is the identity the honest sender used. Otherwise
   the gate refuses honest peers.
4. **No invented gates.** A gate that cannot fail is not a gate.

### The premise about the receive path is stale

`SyncDgpHandler::on_summary` in `crates/octo-network/src/sync/dgp_integration.rs`
is **not** inside `#[cfg(test)]`. It decodes the `SummaryResponse` and pushes the
**raw payload bytes** into the bounded inbound ring without ever reading
`SyncSummary.hmac`; on a decode failure it stores the raw bytes anyway. It is
reachable from `SyncNetworkBridge::on_dgp_object` and
`GossipDispatcher::on_gossip_object`.

`octo-sync` itself has no summary receive method — `SyncSessionManager` builds
summaries and consumes none — and `SyncSummary::verify_hmac` still has no caller
outside the module's own tests. **The fix site is `octo-network`, not
`octo-sync`.** No non-test code drains the inbound ring, so the summary is
queued and never acted on today.

### The second criterion cannot be met by the key this mission proposes

Scope item 1 asks for a per-node key derived from the mission root key **and**
the sender's node id, "so a peer cannot compute another node's MAC". That does
not follow. Every node derives its ring from the **same** caller-supplied
`mission_root_key` — `SyncSessionManager::new` takes it and passes it to
`MissionKeyRing::derive` — because every member must hold it to derive the
transport and execution keys at all. A member therefore derives the victim's
per-node key exactly as the victim does.

`octo-sync` holds no sender-only secret: `SyncConfig` carries `public_key` and
nothing else. Sender-only material would have to be a signature over the
summary, or RFC-0853's §5 session key — both new key material, and a signature
does not fit the 32-byte `hmac` field.

### RFC-0862 records this exact question as open

RFC-0862 §Correction — the transport key's scope: "**Which side is normative is
not decided in this revision.** … The contradiction is recorded so that it is
settled by an RFC decision rather than by whichever sentence a reader happens to
reach." The same section names what turns on it: whether RFC-0957-A2's R17 — an
integrity check bound to the **writer's** key — can be satisfied by anything this
hierarchy defines.

RFC-0862 §Determinism Requirements pins the construction
(`hmac = HMAC-BLAKE3(transport_key, summary_body || node_id)`, "recomputing on
the writer and reader sides must produce the same bytes"), and RFC-0853 §6
defines four mission-scoped roots and no per-node field. RFC-0957-A2's R17 says
meeting it "requires amending an Accepted RFC".

### The first criterion has no sender identity at the refusal site

`SummaryResponse` carries `writer_lsn` and the summaries, and **no node-id
field**. The only identity the handler is handed is the DGP `peer_id`, and on
the only non-test caller — the `stoolap-node` binary — that value is built from
the transport message's `platform_id`, not from
`SyncNodeId = BLAKE3(public_key || mission_id)`, which is the value the MAC
binds. Verifying against it would refuse every honest summary on that path.
Giving the receive path a sender node id means adding a field to a Class-A wire
struct under RFC-0862.

### Blast radius, measured

Changing `transport_key` itself breaks `the_transport_key_is_per_mission_and_not_per_node`
— whose own doc says it "can fail only if someone adds" peer input — and the
byte-exact `the_keys_are_the_rfc_0853_derivation`, and it reaches the adapter's
entry-integrity key, which `SyncSessionManager::new` installs through
`set_integrity_key`. Adding a **separate** summary key leaves all three green.

### The gate does not use the summary

`octo_sync::freshness` and `octo_sync::advertisement` are fed from the WAL-tail
chunk path. No code records an advertisement from a summary, and a summary
carries neither a writer epoch nor an `is_last` flag, so making one admissible
would be a design change rather than wiring.

### What an RFC decision has to settle

1. Whether a summary's authenticator binds the sender, and with what material —
   a signature, RFC-0853's §5 session key, or a per-node derivation whose inputs
   a peer cannot reproduce.
2. How the sender's node id reaches the receive path, given that
   `SummaryResponse` carries none and the transport's `peer_id` is a platform
   id.

The mission's status is unchanged. Nothing was implemented.

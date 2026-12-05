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

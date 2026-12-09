# Mission: 0876 — The Daemon's Outbound Transport Is a Placeholder That Reports Success

> A node built by the default builder installs one `LocalProviderSender` per
> configured provider as its **only** transport sender. That sender's `send`
> returns `Ok(())` **without sending anything**, and it inherits the refusing
> defaults for `send_to_peer`, `send_request`, `send_request_to_peer` and
> `transport_type`. Every non-test caller of the builder gets that transport:
> the CLI daemon builds a real TCP bridge and hands it to the **inbound** poller
> only, never to the node. So a running daemon reports a successful delivery for
> every gossip, announce and forward-response it emits, and delivers none of
> them, while its forward hop fails closed with `PeerUnbound` because no sender
> in the tree can address one peer.

## Status

Open

## RFC

RFC-0876 (Networking): A Request Names Its Recipient by Its Canonical DID —
**Rule G5.19**, which requires delivery to the one node the name resolves to
and forbids the fan-out as a fallback. RFC-0870 (Networking): Distributed
Quota-Router Network — the forwarding procedure (`ForwardRequest` /
`ForwardResponse` / `ForwardReject`) whose send paths this mission measures.
RFC-0858 (Networking): Onion Relay Routing — **§3.2**, which requires a relay
to forward over the transport the layer's transport vector names.

## Dependencies

Blocks every cross-node send the node performs. It is upstream of the relay
work: `0858-a1c-relay-carrier-identity-has-no-owner.md` records that the relay's
forward half "is latent today because `forward_hop` has no non-test caller", and
this mission measures the same substrate one layer down — the node that would
call it has no sender that can carry a frame to a named peer. It is adjacent to
`the-quota-router-receive-path-authenticates-nothing.md`, which covers the
inbound half.

## Summary

### The placeholder

`crates/quota-router-core/src/node/provider.rs:294-311`:

```rust
pub struct LocalProviderSender;

#[async_trait]
impl octo_transport::sender::NetworkSender for LocalProviderSender {
    async fn send(
        &self,
        _payload: &[u8],
        _ctx: &octo_transport::sender::SendContext,
    ) -> Result<(), octo_transport::sender::TransportError> {
        Ok(())
    }
    fn name(&self) -> &str {
        "local-provider-placeholder"
    }
    fn is_healthy(&self) -> bool {
        true
    }
}
```

The payload is ignored, the context is ignored, and the result is `Ok(())`.
The name says what it is. It overrides none of the trait's other methods, so it
inherits `send_to_peer` (`octo-transport/src/sender.rs:193-202`),
`send_request` (`:122-132`) and `send_request_to_peer` (`:163-174`) — all three
of which **refuse** — and `transport_type` (`:151-153`), which returns `None`.

### The builder installs it as the node's only sender

`crates/quota-router-core/src/node/mod.rs:1101-1111`:

```rust
let transport = match self.transport_override {
    Some(t) => t,
    None => {
        let senders: Vec<Arc<dyn NetworkSender>> = self
            .providers
            .iter()
            .map(|_| Arc::new(LocalProviderSender) as Arc<dyn NetworkSender>)
            .collect();
        Arc::new(NodeTransport::new(senders))
    }
};
```

One placeholder per configured provider, and nothing else. `mod.rs:410` states
the assumption that makes this safe: "Production code paths never swap the
transport." `reattach_internal_handler` (`:411-415`) re-registers the handler on
**the node's own** transport, so it cannot substitute a real one.

### Every non-test caller takes the default branch

`QuotaRouterNodeBuilder::transport(...)` (`mod.rs:1085-1088`) is called from
exactly three places in the workspace, all of them test harness crates:
`quota-router-e2e-tests/src/lib.rs:285`,
`crates/quota-router-integration-tests/src/lib.rs:240`, and
`crates/quota-router-integration-tests/tests/l2_adapter_path.rs:87` plus
`tests/layer3_cross_process_tcp.rs:154`. The CLI daemon
(`crates/quota-router-cli/src/commands.rs:209`) does not call it. Neither does
the bootstrap path (`crates/quota-router-core/src/node/mod.rs:844`) nor the
adversarial suite (`quota-router/tests/quota_router_adversarial.rs:454`).

### The daemon builds a real bridge and does not give it to the node

`crates/quota-router-cli/src/commands.rs:299-316` builds a
`PlatformAdapterBridge` over a `TcpAdapter`, wraps it in a **second**
`NodeTransport`, and passes that second transport to the inbound poller:

```rust
let mesh_transport = Arc::new(octo_transport::node_transport::NodeTransport::new(vec![
    sender,
]));
node.reattach_internal_handler();

let poller =
    octo_transport::adapter_poller::PlatformAdapterPoller::new(adapter, domain, mesh_transport);
tokio::spawn(async move { poller.run().await });
```

The node's `transport` field is never replaced — it is an `Arc<NodeTransport>`
on an already-built `Arc<QuotaRouterNode>`, so it cannot be. The daemon receives
over TCP and sends into the placeholder. RFC-0870's own status line records the
poller as closing "the **inbound** gap for `PlatformAdapter`", which is exactly
the half that was built.

### What that costs, measured at the call sites

| Outbound path                                     | Call                                                                        | Result with the placeholder transport                                                                                                                                      |
| ------------------------------------------------- | --------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Capacity gossip                                   | `self.transport.broadcast(&payload, &ctx)` — `mod.rs:614`                   | Returns the placeholder count as a success count. Nothing is sent.                                                                                                         |
| Announce                                          | `self.transport.broadcast(&payload, &ctx)` — `mod.rs:655`                   | Same.                                                                                                                                                                      |
| Forward response, forward reject, announce reply  | `node.transport.send_best(...)` — `handler.rs:474, 516, 543`                | `send_best` returns `Ok` on the first healthy sender. Nothing is sent.                                                                                                     |
| Forward hop to a named peer (RFC-0876 Rule G5.19) | `node.transport.send_to_peer(...)` — `handler.rs:366-368`, `mod.rs:793-796` | Every sender answers `Unsupported`, so `NodeTransport::send_to_peer` returns `PeerUnbound` (`octo-transport/src/node_transport.rs:186-191`). The forward **always** fails. |
| Carrier-pinned send (RFC-0858 §3.2)               | `send_via_transport_type` — `node_transport.rs:86-129`                      | No sender declares a code, so the function **falls back to `send_best`** (`:126-128`) and the pinning is void.                                                             |

Two of these are silent. A gossip broadcast returns `N` successes for `N`
configured providers and puts nothing on the wire; a forward response returns
`Ok` and reaches no one, so the requesting node's pending entry is never
completed and the requester times out with no signal that the reply was
dropped rather than lost in transit. The forward hop, by contrast, fails
closed — `handler.rs:368` propagates the `PeerUnbound` with `?`, and
`mod.rs:797-801` cancels the pending request and records `send_failed`. The
asymmetry is the defect: the paths that should fail loudly report success, and
the one path that fails loudly can never succeed.

### No sender in the tree can address one peer, or declare a carrier

`octo_transport::sender::NetworkSender` has three non-test implementations in
the workspace, and none of them overrides `send_to_peer`, `send_request`,
`send_request_to_peer` or `transport_type`:

| Implementation          | Site                                                | `send`                  | Peer / request / code   |
| ----------------------- | --------------------------------------------------- | ----------------------- | ----------------------- |
| `PlatformAdapterBridge` | `octo-transport/src/adapter_bridge.rs:99`           | real, via the adapter   | all inherited — refuses |
| `LocalProviderSender`   | `crates/quota-router-core/src/node/provider.rs:297` | `Ok(())`, sends nothing | all inherited — refuses |
| `DummySender`           | `crates/quota-router-core/src/node/mod.rs:964`      | `Ok(())`, sends nothing | all inherited — refuses |

Every other `impl NetworkSender` in the workspace is under `#[cfg(test)]` or
lives in a `*-tests` harness crate. So `send_to_peer` has no implementation
outside tests, `send_request` has none outside tests, and `transport_type`
returns `None` for every real sender.

### Why the tests do not catch it

The tests that wire a real transport call `.transport(transport)`, which no
non-test caller does — so they exercise a path the daemon never takes. The
tests that use the default builder assert only that nothing panics:
`broadcast_gossip_does_not_panic` (`mod.rs:1664`) and
`broadcast_announce_does_not_panic` (`mod.rs:1682`). A sender that returns
`Ok(())` while sending nothing satisfies both trivially. This is a gate that
cannot fail, and the failure it would have caught is the whole outbound half of
the node.

## Acceptance Criteria

- [x] **A sender that sends nothing MUST NOT report success.** `LocalProviderSender::send`
      returns an error (the existing `TransportError::Unsupported` is the honest
      answer) instead of `Ok(())`, so a node with no real carrier cannot report
      a delivery it did not make. Every test that currently passes because the
      placeholder returns `Ok` is updated to assert the refusal.
      **Met in `70034a435`.** `send` now returns `Unsupported` naming the
      placeholder, and `is_healthy` deliberately stays `true` so the refusal
      surfaces as `Unsupported` rather than being silently skipped as an
      unhealthy transport. The gate
      `a_placeholder_sender_does_not_claim_a_delivery_it_did_not_make` asserts a
      default-built node reports **zero** deliveries for gossip and for an
      announce, and was **mutation-checked in the failing direction**: with
      `send` restored to `Ok(())` it fails 1 against 0.
      **One deviation from the criterion as written, recorded rather than
      hidden:** the four handler tests that depended on the lie were given a
      **capturing sender** instead of being rewritten to assert the refusal.
      Their subject is the handler's decision, and asserting a refusal would
      have removed that coverage — they would have tested only that a node with
      no carrier refuses, which is what the new gate already covers.
- [ ] **The default builder MUST NOT produce a node that cannot send.** Either
      `build()` refuses when no real sender is installed, or the placeholder is
      removed from the builder and callers must supply a transport. Whichever is
      chosen, a node that cannot put a byte on the wire is not constructible by
      accident.
- [ ] **The daemon's node MUST send over the transport the daemon built.** The
      CLI installs its TCP bridge into the node's transport — the builder takes
      it, so `node.transport` and the poller's transport are the same object —
      or the daemon refuses to start. A daemon that receives over TCP and sends
      into a placeholder is not a working node.
- [ ] **The forward hop's impossibility is resolved, not documented.** Either a
      non-test sender implements `send_to_peer` for a carrier that reaches one
      peer (the TCP bridge is the obvious candidate), or the forward path is
      declared unbuilt and removed from the node. RFC-0876 Rule G5.19 is not
      satisfied by a path that can only return `PeerUnbound`.
- [ ] **Carrier pinning cannot be silently void.** `send_via_transport_type`'s
      fallback when no healthy sender declares a code
      (`octo-transport/src/node_transport.rs:126-128`) either becomes an explicit
      caller opt-in or is removed. As it stands, a caller that asks for a named
      carrier gets an unnamed one and is told only in a doc comment.
- [ ] **A gate exists that fails today.** At least one test asserts the property
      that is currently violated — that a node's outbound send reaches a sender
      that actually transmits — and it is verified to fail against the current
      tree before the fix and to pass after it.
- [ ] `cargo clippy -p quota-router-core -p octo-transport --all-targets -- -D warnings`
      is clean, and `cargo fmt --all -- --check` is clean.

## Must Not Happen

- **Do not fall back to the fan-out for a named recipient.** RFC-0876 Rule G5.19
  forbids it, and `NodeTransport::send_to_peer`'s `PeerUnbound` refusal is
  correct behaviour. The fix is a sender that can address one peer, not a
  fallback that delivers to peers the rule does not name.
- **Do not close this by deleting the forwarding path.** The forward hop failing
  closed is the substrate telling the truth; removing the caller would hide the
  gap rather than close it.
- **Do not add a gate that cannot fail.** The two `*_does_not_panic` tests are
  the shape to avoid: they pass against a sender that sends nothing.
- **Do not make `send` return `Ok` for a sender that did not transmit.** That is
  the defect this mission exists to remove.
- **Do not keep a parallel outbound path.** One transport per node: the node's
  transport is the transport its daemon built.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### The asymmetry is the finding, not the placeholder

A placeholder named `local-provider-placeholder` is not itself a defect; a
substrate needs one to satisfy a type signature. The defect is that it is
installed as a node's **only** sender and that it answers `Ok`, which converts
an honest "not built" into a silent "delivered". The one path that reports
honestly — the forward hop's `PeerUnbound` — is the one that can never succeed.
A reader who sees gossip succeed and a forward fail will conclude the opposite
of the truth about which half is built.

### `dispatch_response` and the pending registry are unreachable outside tests

`octo-transport/src/sender.rs:109-113` already records that
`NodeTransport::dispatch` never consults the pending registry, so an
asynchronous reply is never delivered and `send_request` "can only succeed
through a sender whose `send_request` returns the reply bytes synchronously".
This mission measures the other half of that statement: no sender outside tests
implements `send_request` at all. The request/response substrate built by
`missions/claimed/0870k-transport-request-response.md` therefore has no
non-test carrier, which its own AC-7 and AC-8 anticipate — AC-7 asserts that a
sender without a `send_request` impl returns an error, and AC-8 supplies a
test-only sender for the round trip. Nothing in the tree contradicts that
mission; this note records where its substrate currently stands.

### What AC1 does not close

AC1 removes the lie. It does not give the node a carrier, and the four
remaining criteria are each an **either/or that an owner has to choose**:

- **AC2** — the builder refuses to produce a node with no real sender, **or**
  the placeholder leaves the builder and callers must supply a transport.
- **AC3** — the daemon installs its TCP bridge into the node, **or** the daemon
  refuses to start.
- **AC4** — a non-test sender implements `send_to_peer`, **or** the forward path
  is declared unbuilt and removed.
- **AC5** — `send_via_transport_type`'s fallback when no sender declares a code
  becomes an explicit caller opt-in, **or** it is removed.

With AC1 landed, the daemon's outbound paths now fail loudly instead of
silently, which is the honest state — and it makes AC3 urgent rather than
cosmetic: a daemon whose node has no carrier now reports errors on every
gossip, announce and forward response it emits, where before it reported
success. That is the correct signal, and it is not a regression.

### `DummySender` has the same shape and is not a live instance

The table above lists `DummySender` (`crates/quota-router-core/src/node/mod.rs:964`)
alongside `LocalProviderSender` as a non-test sender whose `send` answers
`Ok(())` while transmitting nothing. It was **deliberately left unchanged** in
`70034a435`, because its `Ok(())` is never exercised: `dummy_transport()` is
passed to `BootstrapOrchestrator::discover_peers`, which threads it to
`send_bootstrap_requests` as `_transport` — an unused parameter — and contacts
each seed over **direct TCP** (`octo-transport/src/bootstrap.rs:327-338`). The
comment in `mod.rs` saying the orchestrator "does not route through the
transport" is accurate. A reader who sees three no-op senders and assumes three
live defects would be wrong about this one.

### Verified

Read against the tree at `f654a9abb` on `next`: `LocalProviderSender`'s full
impl; the builder's transport resolution and `transport_override`; every call
site of `QuotaRouterNodeBuilder::transport(...)` and
`QuotaRouterNode::builder()` in the workspace; the CLI's bridge construction,
`mesh_transport`, `reattach_internal_handler` and poller wiring; the five
outbound call sites in the table; `NodeTransport::send_to_peer`,
`send_via_transport_type` and `send_best`; the four `NetworkSender` trait
defaults; and the three non-test `impl NetworkSender` blocks, each checked
against the nearest preceding `#[cfg(test)]` to confirm the rest are test-only.

### Not verified

- **Whether any other binary or script builds a node with a real transport.**
  The workspace's non-test builder callers were enumerated, but a deployment
  path outside this tree (an operator's own harness, a container entry point
  under `scripts/`) was not.
- **Whether any existing test depends on the placeholder's `Ok(())`.** The
  `*_does_not_panic` tests certainly do not need it, but the full effect of
  making `send` refuse was not measured by running the suites; that is the first
  thing the claimant should measure.
- **Whether a per-peer TCP path is the right shape for `send_to_peer`.** The
  TCP bridge is named as the obvious candidate because a TCP connection reaches
  one peer, but this mission does not specify it — RFC-0876 Rule G5.19 states
  the requirement, and the carrier that satisfies it is a design decision.

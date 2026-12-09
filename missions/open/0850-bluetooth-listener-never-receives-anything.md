# Mission: 0850 Bluetooth Listener Never Receives Anything

> The Bluetooth adapter fragments on send and cannot receive at all. Its
> listener holds a sender it never uses, so `receive_messages` drains a
> channel that is always empty.

## Status

Open

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — **§8.5 Carrier
Ceilings** (BLE's strategy is "Multi-advertisement reassembly") and **§9
Envelope Fragmentation** (§9.3 Deterministic Reassembly).

## Dependencies

None blocking.

## Summary

### The listener never sends

`ble_listener` (`crates/octo-adapter-bluetooth/src/lib.rs:160-199`) takes
`_tx: mpsc::Sender<RawPlatformMessage>` and never uses it. Its body is a
retry loop around `bluetoothctl scan on` followed by a sleep, and the only
explanation is a comment:

```rust
// Simulate periodic BLE message polling
// In production, this would use a proper BLE library
// to subscribe to GATT characteristic notifications
```

The parameter is underscore-prefixed, so the compiler does not warn. Nothing
ever reaches the channel.

### What follows from that

- `receive_messages` (`:252-263`) drains `self.rx`, which is therefore always
  empty. The adapter cannot receive any message, from any peer, ever.
- `send_message` frames the envelope into §9 fragments through
  `fragment_frame::frame_envelope` (`:226`) and queues them, so the adapter
  transmits a format whose reassembly it never performs.
- The only `FrameReassembler` in the crate is at `:585`, inside the
  `#[cfg(test)]` module that starts at `:386`. The test
  `send_message_queues_frames_that_fit_and_reassemble` reassembles with a
  **test-local** reassembler, so it proves the frames are well-formed while
  the adapter itself has no reassembly path. A test that assembles its own
  evidence cannot fail on the missing half.
- Even if the listener produced frames, `canonicalize` (`:265-294`) calls
  `from_wire_bytes`, which requires exactly an envelope, so a `DOT/F/` frame
  would be refused there.

### Why this is filed separately from the capability-flag mission

`missions/open/0850-thirteen-adapters-advertise-fragmentation-they-do-not-implement.md`
is about what `supports_fragmentation` claims. This mission is about a receive
path that does not exist, which is a different defect with a different fix:
the flag is not the thing that is wrong here, and setting it `false` would
hide a real gap behind a truthful one — which that mission's own "Must Not
Happen" forbids for BLE.

This mission asserts nothing about any other adapter's receive path.

## Acceptance Criteria

- [ ] Either `ble_listener` subscribes to the configured GATT characteristic
      and forwards received frames to `self.tx`, or the adapter's capability
      report and module documentation state plainly that it cannot receive. A
      capability flag that overstates what an adapter does is worse than one
      that understates it, because a caller can route around a known
      limitation and cannot route around an unknown one.
- [ ] If a receive path lands, `receive_messages` reassembles §9 fragment
      sets before yielding a `RawPlatformMessage`, through the shared codec in
      `octo_network::dot::fragment_frame` and a bounded
      `FrameReassemblyStore`. The encode half already exists; the reassembly
      half is what is missing.
- [ ] A test proves the adapter's **own** receive path reassembles what its own
      send path framed. The existing test reassembles with a local
      reassembler and would keep passing if the receive half were deleted, so
      it does not satisfy this criterion.

## Must Not Happen

- **Do not add a reassembly buffer to `receive_messages` while the listener
  still never sends.** A store that can never be fed is unreachable code, and
  unreachable defensive code is the same defect as a gate that cannot fail.
- **Do not implement reassembly in `canonicalize`.** Reassembly belongs in the
  receive path, before a `RawPlatformMessage` is yielded; a `canonicalize`
  that reassembles would be parsing a message it was never handed.
- **Do not relax `canonicalize`'s parse** to accept a `DOT/F/` frame as an
  envelope. That is how a partial message becomes a dispatched one.
- **Do not satisfy this by setting `supports_fragmentation: false`.** The send
  path does fragment; the missing half is the receive path.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### Verified

The unused `_tx` parameter, the scan-and-sleep loop body, the comment naming
GATT notifications as future work, `receive_messages` draining `rx`, the
`frame_envelope` call in `send_message`, the single `FrameReassembler` use
inside `#[cfg(test)]`, and `canonicalize`'s exact-length parse were all
checked against the tree before filing.

### Relationship to the neighbouring missions

Independent of the capability-flag mission, which governs what
`supports_fragmentation` claims, and of
`0850-adapters-diverge-on-the-wire-encoding-of-a-whole-message`, which governs
the receive-side payload convention.

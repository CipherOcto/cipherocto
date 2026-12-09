# Mission: 0850 Four Adapters Cannot Transmit Any Envelope

> **Updated for RFC-0850 v2.0.0.** All four carriers now transmit: Bluetooth,
> LoRa, Twitter and Bluesky each adopt the §9.5 codec and carry a bare envelope
> in 2 frames (the header shrank from 68 to 20 bytes, which is what took
> Bluetooth, LoRa and Twitter from 3 frames to 2). What remains open is the
> receive half — Twitter and Bluesky return `Ok(vec![])`, and LoRa's listener
> rejects the `DOT/F/` lines its own send path produces, which is now filed
> separately as `missions/open/0850-lora-drops-every-frame-it-transmits.md`.
> The §8.5 columns this mission cites are withdrawn; the ceiling rulings are
> unchanged.

> A DOT envelope is a fixed 282 bytes, and its `DOT/1/` wire frame is a fixed 382 characters. BLE declares 244 bytes, LoRa 256, Twitter 280 characters and Bluesky 300 — so all four are below a length nothing can reduce. None can transmit anything, and none had a test that would have said so.

## Status

Open — all four adapters now transmit. What remains is polling.

**Ruling received.** §8.5 says the gateway fragments, but `PlatformAdapter` has
no fragment ingress, so that is impossible. The ruling is that the constrained
carriers get a **dedicated shared substrate that adapters build on**, in the
same way most adapters build on UDP or TCP — adapter-internal fragmentation,
implemented once rather than per adapter. `octo-network`'s `dot::fragment_frame`
is that substrate, and RFC-0850 §9.5 now specifies its wire layout and frame
budget normatively.

**Second ruling received — what a fragmented envelope looks like on a public
platform.** Fragments are posted as **ordinary independent posts**. No
reply-chaining, no thread structure, and only a DOT-aware receiver reassembles
them. The platform's social surface is unchanged and no thread semantics are
invented. Reassembly does not depend on the platform preserving ordering or
structure, because §9's frames are self-describing and carry their own index,
total and hash.

**Third ruling — send and receive together.** Both halves landed in the same
change, which is what makes the fragment mode safe: a receiver never sees a
frame `canonicalize` cannot parse.

| Adapter     | Ceiling | Send | Receive | Round-trip test |
| ----------- | ------- | ---- | ------- | --------------- |
| `bluetooth` | 244 B   | yes  | n/a — queues frames | yes |
| `lora`      | 256 B   | yes  | n/a — writes lines  | yes |
| `twitter`   | 280 ch  | yes  | yes                 | yes |
| `bluesky`   | 300 ch  | yes  | yes                 | yes |

**What is still open is polling.** `receive_messages` on Twitter and Bluesky
still returns `Ok(vec![])` with its original TODO — the reassembly seam exists
and is tested, but nothing feeds it until the platform timelines are polled.
That is why this mission is still open rather than closed.

## RFC

RFC-0850 (Networking): Deterministic Overlay Transport — **§8.5 Carrier-Specific
Fragmentation** (the Max Payload column and the Fragment Strategy column), and
the **v1.7.2** / **v1.7.3** amendments that ratified BLE's 244-byte ceiling.

## Dependencies

None blocking. Related but separately claimable:
`0850-adapter-carrier-ceilings-disagree-with-rfc-0850` (which values the
ceilings are) and
`0850-thirteen-adapters-advertise-fragmentation-they-do-not-implement`
(which capability flags are claimed). This mission is about **whether the
carrier can carry a frame at all**.

## Summary

### The envelope length is fixed, and two ceilings sit below it

`DeterministicEnvelope` has exactly one wire length. `from_wire_bytes`
rejects anything else:

```rust
// crates/octo-network/src/dot/envelope.rs:160-167
const SIGNING_LEN: usize = 218;
const SIGNATURE_LEN: usize = 64;
const WIRE_LEN: usize = SIGNING_LEN + SIGNATURE_LEN;

if data.len() != WIRE_LEN {
    return Err(DotError::Serialization(format!(
        "Invalid wire envelope length: expected {}, got {}",
```

So every envelope is **282 bytes**, always. There is no short envelope.

That fixes the byte length. It also fixes the **character** length of the
`DOT/1/` wire frame every text-mode adapter produces, because base64 is ASCII
and therefore one byte per character:

```
282 bytes  ->  base64 (no pad, 282 = 3 x 94)  ->  376 chars
"DOT/1/" + 376                               ->  382 chars
```

**382 characters, always.** Four adapters sit below one of those two fixed
lengths, by two distinct mechanisms:

| Adapter     | Declares | Fixed frame it must fit | Guard | Result                        |
| ----------- | -------- | ----------------------- | ----- | ----------------------------- |
| `bluetooth` | 244 B    | 282 bytes               | yes   | **rejected, every send**      |
| `lora`      | 256 B    | 282 bytes               | yes   | **rejected, every send**      |
| `twitter`   | 280 ch   | 382 chars               | no    | **posts 382, over by 102**    |
| `bluesky`   | 300 ch   | 382 chars               | no    | **posts 382, over by 82**     |

Both guards are RFC-conformant in shape. RFC-0850 §8.5 opens with:

> When an envelope exceeds the adapter's `max_payload_bytes`, the gateway
> fragments it per Section 9.

So applying the ceiling to the envelope is what the RFC says to do. The defect
is that the mandated next step — fragmenting — does not happen.

`twitter` and `bluesky` fail differently and more quietly. Neither has a size
guard at all, so both post a frame the platform will refuse:

```rust
// crates/octo-adapter-twitter/src/lib.rs:186-191 — no guard
let wire_bytes = envelope.to_wire_bytes();
let encoded = Self::encode_envelope(&wire_bytes);
let tweet_id = self.post_tweet(&encoded).await?;
```

Their declared ceilings are **correct platform limits** — Twitter really does
cap at 280 characters and Bluesky at 300 graphemes. The defect is that the
adapter's own wire form is 382 characters, so the correct limit is exceeded on
every single call by 102 and 82 characters respectively, and nothing in the
adapter compares anything against it.

### BLE: the ratified ceiling and the declared capability contradict each other

RFC-0850 v1.7.2 ratified BLE at 244 bytes and v1.7.3 confirmed it. §8.5's
Fragment Strategy column for BLE reads **"Multi-advertisement reassembly"**,
which is only coherent if a single advertisement carries at most 244 bytes —
the reasoning v1.7.2 itself gave.

`octo-adapter-bluetooth` declares `supports_fragmentation: false` and implements
no splitting or reassembly. So the adapter declares the ratified ceiling, does
not fragment, and therefore rejects every 282-byte envelope. BLE transmits
nothing.

### LoRa is worse: the fragmenter exists, is tested, and is unreachable

`LoraAdapter::split_for_lora` is `pub`, splits at 256, and has four passing
tests (`src/lib.rs:496-530`) covering small, large, empty and exact-boundary
input. It has **zero non-test call sites**. The send path rejects at the size
gate before the splitter could ever be reached:

```rust
// crates/octo-adapter-lora/src/lib.rs:240-246
if wire_bytes.len() > Self::max_payload_bytes() {
    return Err(transport_err(format!(
        "Envelope too large: {} > {}",
```

So LoRa carries fully-tested fragmentation machinery that nothing calls, while
declaring `supports_fragmentation: false`, while §8.5 lists LoRa as
"**Mandatory** fragmentation, duty-cycle aware". Three statements, none
compatible.

### Nineteen adapters advertise a ceiling they never enforce on send

Six adapters apply a send-side size guard to the envelope: `bluetooth`,
`discord`, `lora`, `matrix`, `matrix-sdk`, `nostr`. The other nineteen declare a
`max_payload_bytes` and never compare an outbound frame against it.

`quic` is a **third category** and must not be counted with either group. It
does compare against the ceiling, but on the **receive** side, and against a
different quantity — an attacker-declared frame length, not an outbound
envelope:

```rust
// crates/octo-adapter-quic/src/lib.rs:268 — decode_frame_header
let payload_len = frame_len - 2;
if payload_len as usize > Self::max_payload_bytes() {
    return Err(format!(
        "payload too large: {payload_len} > {}",
        Self::max_payload_bytes()
    ));
}
```

That guard exists to stop a 6-byte header declaring `frame_len = 0xFFFFFFFF`
from driving a ~4 GB allocation. It is a correct DoS guard, and it is not a
send-side ceiling at all. So `max_payload_bytes` means a **third** thing for
QUIC — an inbound frame bound — on top of meaning "payload ceiling" and
"character limit" elsewhere.

This means `CapabilityReport.max_payload_bytes` is, for nineteen of
twenty-five adapters, a number that constrains no outbound frame. A caller
sizing a payload from it is reading an advisory value as an enforced limit.

### The root cause: the adapter trait has no fragment ingress

§8.5 assigns fragmentation to the gateway:

> When an envelope exceeds the adapter's `max_payload_bytes`, the gateway
> fragments it per Section 9.

The gateway has no way to do that. `PlatformAdapter` exposes exactly seven
methods — `send_message`, `receive_messages`, `canonicalize`, `capabilities`,
`domain_id`, `platform_type`, `replay_protection` — and the only one that puts
bytes on a carrier is:

```rust
async fn send_message(
    &self,
    domain: &BroadcastDomainId,
    envelope: &DeterministicEnvelope,
    payload: &[u8],
) -> Result<DeliveryReceipt, PlatformAdapterError>;
```

It takes a **whole envelope**. There is no fragment parameter, no fragment
method, and no way to hand an adapter a partial frame. Since every envelope is
a fixed 282 bytes, a gateway that wanted to fragment per §9 would have to call
`send_message` several times with complete envelopes — which is not
fragmentation, it is duplicate delivery.

So fragmentation is necessarily **adapter-internal**, and §8.5's sentence
describes an architecture the trait cannot express. IRC is the only adapter
that does it, and it does it inside `send_message` — splitting the encoded
string and enqueueing each chunk itself (`src/lib.rs:1205-1223`). No gateway
code participates.

This reframes the rest of the mission:

- **The nineteen unenforced ceilings are not obviously a defect.** If the
  gateway fragments, an adapter need not self-reject. Under that reading the
  six adapters carrying a size guard are the deviation — they refuse a frame
  the gateway was supposed to have split. The RFC does not say which reading
  is right, and this mission must not pick one.
- **BLE and LoRa cannot be fixed by the gateway at all.** Their ceilings sit
  below the fixed envelope length, so the only route is internal
  fragmentation — which is exactly what `split_for_lora` was written for and
  never wired to.

`split_for_lora` is therefore not accidental dead code. It is the intended
mechanism, abandoned one wiring step short of working, behind a size gate that
rejects the frame before it could be reached.

### Both numbers are already stated together, in RFC-0858

RFC-0858 §2.7.7 states BLE's ceiling and the envelope's fixed length **in the
same paragraph**, and does not draw the conclusion:

> The operative outcome is unchanged and is stated in the same terms as before:
> BLE's ceiling is **244 bytes**, which is below the 1686-byte threshold at the
> minimum permitted route, so **BLE is excluded from every onion route**. The
> DOT envelope itself occupies a fixed **282 bytes** of that budget (the
> serialized RFC-0850 `DeterministicEnvelope` without its payload).

244 and 282, adjacent, and 244 is smaller. RFC-0858 does not notice because it
is reasoning about onion routes, where BLE is excluded anyway and so never
binds. The exclusion hides the problem: BLE is excluded from onion routes for
being too small, and independently cannot carry a bare envelope for the same
reason. Exclusion from onion routing is not a reason to leave the carrier
unable to transmit a single frame.

That same paragraph also gives the reason the ceiling correction was invisible
in review — the two numbers were read separately, in two documents, by two
readers, neither of whom was asking whether the carrier works at all.

### Why this stayed invisible

Neither defect had a test that could see it.

`octo-adapter-lora` has **no test that calls `send_message`** at all — its test
module is synchronous and covers the splitter, the codec and the capability
report. `octo-adapter-bluetooth` has exactly one `send_message` test, and it
asserts the receipt property, not the size gate; it passed at 512 because 282
fitted under 512.

`twitter` and `bluesky` are invisible for a third reason: their declared
ceilings are asserted only against themselves. `twitter`'s only mention of 280
outside the constant is `assert_eq!(caps.max_payload_bytes, 280)`
(`src/lib.rs:427`), which restates the constant rather than testing the frame
against it. Nothing in either crate measures the encoded length.

The BLE defect surfaced only when the ceiling was corrected to its ratified
value and a previously-passing test began failing — that is, by accident, as a
side effect of an unrelated correctness fix. The other three have not surfaced
at all.

## Acceptance Criteria

- [x] An RFC decision rules **who** fragments: §8.5 says the gateway, but
      `PlatformAdapter` has no fragment ingress, so only an adapter can do it.
      **Ruled: adapters fragment internally, on a shared substrate.**
      `dot::fragment_frame` is that substrate. RFC-0850 §8.5's "the gateway
      fragments it" is still the normative text and still describes an
      architecture the trait cannot express — it needs amending to match.
- [x] `octo-adapter-bluetooth` implements multi-advertisement reassembly
      through the substrate. It no longer reverts to 512.
- [x] `octo-adapter-lora`'s `split_for_lora` is removed. It was not merely
      dead: it chunked raw bytes with no §9 header, so its chunks carried no
      index, total or hash and could be neither reassembled nor verified. Its
      four tests asserted that `chunks()` round-trips, which is a property of
      `chunks()` and not of a fragment format.
- [x] **Twitter and Bluesky adopt the substrate on send and receive
      together.** Both halves landed. Each fragment is posted as an ordinary
      independent post; `reassemble_received` collapses completed sets into a
      `DOT/1/` message, so `canonicalize` needs no change and never sees a
      frame it cannot parse.
- [x] The product question is answered: fragments are **ordinary independent
      posts**, with no reply-chaining and no thread structure. Only DOT-aware
      receivers reassemble them, so the social surface is unchanged.
- [x] A test proves the round trip for each of the four adapters — every frame
      fits the carrier's ceiling, and the frames reassemble to the original
      envelope.
- [ ] **Twitter and Bluesky `receive_messages` poll their timelines.** Both
      still return `Ok(vec![])` behind their original TODOs, so the reassembly
      seam is tested but never fed by traffic. This is the remaining reason
      the mission is open.
- [ ] LoRa gains a `send_message` test. An adapter whose send path has no test
      cannot be said to work. Its framing is covered, but the serial write is
      not.

## Must Not Happen

- **Do not revert BLE to 512.** v1.7.2 named that value as the wrong one and
  gave the reason; v1.7.3 ratified the correction.
- **Do not decide in code whether the gateway or the adapter fragments.** The
  trait makes gateway fragmentation impossible and §8.5 says the gateway does
  it. Both cannot stand, and choosing one in an adapter is a ruling this
  mission is not entitled to make.
- **Do not relax the guard to compare the payload instead of the envelope.**
  §8.5 says "When an envelope exceeds the adapter's `max_payload_bytes`", so
  the guard is conformant. Comparing the payload would make the failure
  disappear without making BLE able to transmit.
- **Do not shorten `DeterministicEnvelope`.** The 282-byte fixed length is
  enforced on decode by every adapter that parses one.
- **Do not treat this as a test-only fix.** The tests now pin the defect;
  pinning is not repairing.
- **Do not fold this into the ceilings or fragmentation-overclaim missions.**
  Those ask which number and which flag are right. This asks whether the
  carrier can carry a frame at all, and it is separately claimable.

## Claimant

(unclaimed)

## Pull Request

(none)

## Notes

### How this was found

Correcting `octo-adapter-bluetooth` from 512 to the ratified 244 made
`send_message_issues_no_receipt_when_nothing_was_transmitted` fail with
`Envelope too large: 282 > 244`. The natural reading was a stale test. It was
not: the test asserts a real property, and the ceiling correction exposed that
the property's happy path had become unreachable.

The receipt test was repaired to assert the property rather than the specific
guard, and two characterization tests were added — one per adapter — pinning the
ceiling-below-envelope-length fact. Those tests are **characterization, not
specification**: they record that neither adapter can currently transmit, so
landing reassembly has to update them deliberately.

### Verified

`DeterministicEnvelope::to_wire_bytes` / `from_wire_bytes` were read at
`crates/octo-network/src/dot/envelope.rs:144-167`, confirming 218 + 64 = 282
and the exact-length rejection. The 382-character wire frame was computed from
the adapters' own `encode_envelope` (`format!("DOT/1/{}", base64_nopad(..))`)
and checked arithmetically: 282 = 3 x 94, so base64 yields exactly 376
characters with no padding, and 6 + 376 = 382. Both size guards were read at
`crates/octo-adapter-bluetooth/src/lib.rs:219` and
`crates/octo-adapter-lora/src/lib.rs:240`. Twitter's unguarded send was read at
`crates/octo-adapter-twitter/src/lib.rs:186-191` and Bluesky's at
`crates/octo-adapter-bluesky/src/lib.rs:227-231`. `split_for_lora` was
confirmed to have no non-test caller by searching the whole crate tree. The
guard was enumerated across all twenty-five adapters by grepping for
`wire_bytes.len() > Self::max_payload_bytes()`, and then re-checked by listing
every non-declaration use of `max_payload_bytes` in each crate — which is how
QUIC's receive-side guard was separated from the six send-side ones, and how
`bluesky`'s and `twitter`'s only remaining uses were confirmed to be the
characterization tests added by this mission rather than guards. The `PlatformAdapter` trait was
read at `crates/octo-network/src/dot/adapters/mod.rs:99-131`, confirming no
fragment ingress. IRC's internal splitting was read at
`crates/octo-adapter-irc/src/lib.rs:1205-1223`, confirming fragmentation happens
inside `send_message` with no gateway participation. §8.5's opening sentence and
both the Max Payload and Fragment Strategy columns were read directly.

---
name: stub-rpc-handlers-answer-queries-they-never-ran
description: "Five octo-whatsapp IPC handlers answer with a result they never reached: envelope.send reports status queued_for_phase2 when nothing was queued, actions.escalate mints an escalation_token UUID for an escalation it never dispatched, chats.list returns an empty array with count 0 for a daemon that never queried anything, messages.list returns an empty array, and media.info resolves every token to null. All five are advertised as MCP tools with descriptions that promise the behaviour. The tree already has RpcErrorCode::Unimplemented (-32060), so a refusal needs no new wire code. What is undecided is whether the advertised surface should refuse or stop being advertised."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0850
---

# Mission `stub-rpc-handlers-answer-queries-they-never-ran` v1.0

## Status

**Decided and implemented.** The six handlers now refuse with `Unimplemented`
(-32060) rather than answering a query they never ran, and the MCP tool
descriptors plus the two skill documents say so.

The decision the tree did not contain was whether an unimplemented method
should stay advertised to agents. It is resolved as: **stay advertised, and
disclose**. Removing the tools would change an MCP surface other work may be
building against, while an agent that is told the method refuses cannot
mistake the refusal for an empty result. The disclosure is in three places —
the tool description, `wa-mcp.md`, and the `wa-monitor.md` workflow that
previously instructed agents to call `chats.list` first.

The findings below are kept as the record of what was measured.

## Correction — what has landed since this was filed (2026-12-09)

Verified by reading `crates/octo-whatsapp/src/ipc/handlers/`,
`crates/octo-whatsapp/src/mcp_server.rs` and the two skill documents at
`8bd26ef43`. The finding is fully landed; only the filename still says the
defect exists.

**Claims that no longer hold.** All five rows of the handler table.

| Handler                | Now                                                                      |
| ---------------------- | ------------------------------------------------------------------------ |
| `envelope.send`        | refuses — `handlers/envelope_send.rs:93` `RpcErrorCode::Unimplemented`   |
| `envelope.send-native` | refuses — `handlers/envelope_send_native.rs:112`                         |
| `actions.escalate`     | refuses, mints no token — `handlers/actions_escalate.rs:4`, `:32`, `:53` |
| `chats.list`           | refuses — `handlers/chats_list.rs:3`, test at `:61`                      |
| `messages.list`        | refuses — `handlers/messages_list.rs:2`, test at `:59`                   |
| `media.info`           | refuses — `handlers/media_info.rs:5`, test at `:56`                      |

The decision the file records ("stay advertised, and disclose") is implemented
in three places, as stated: the MCP tool descriptors
(`crates/octo-whatsapp/src/mcp_server.rs:260`, `:331`, `:590`, `:606`, `:611`,
`:865`), `crates/octo-whatsapp/assets/skills/wa-mcp.md:237`, `:281`, `:553`,
`:579`, `:587`, `:894`, and
`crates/octo-whatsapp/assets/skills/wa-monitor.md:44`.

**What remains open.** Nothing in the finding. The methods themselves are still
unimplemented — that is what the refusal says, not a defect.

**Not verified.** I did not run the handler tests, and I did not check whether an
agent-facing surface outside these three places still advertises the methods as
working.

## The finding

Five handlers in `crates/octo-whatsapp/src/ipc/handlers/` return a success
result describing work that never happened.

| Handler            | Returns                                             | What a caller concludes                    | Self-labelled?              |
| ------------------ | --------------------------------------------------- | ------------------------------------------ | --------------------------- |
| `envelope.send`    | `{"status": "queued_for_phase2", ...}`              | the envelope is queued for delivery        | only by the status string   |
| `actions.escalate` | `{"escalation_token": <uuid>, "dispatched": false}` | an escalation exists and has an identifier | yes (`dispatched`, `phase`) |
| `chats.list`       | `{"chats": [], "count": 0, "limit": limit}`         | this account has no chats                  | **no**                      |
| `messages.list`    | `{"messages": [], "limit": limit, "phase": ...}`    | this peer has no messages                  | partly (`phase`)            |
| `media.info`       | `{"info": null, "media_ref_token": token}`          | the token resolves to no metadata          | partly (`phase`)            |

The worst of them is `envelope.send`. Its own module doc says the transport is
"stubbed at `queued_for_phase2`", and the response reports exactly that string
as a **status** — so a caller scripting against the RPC reads the envelope as
accepted and pending. Nothing was read off disk into a queue, nothing was
scheduled, and no later event will ever deliver it. `envelope.send-native`
sits next to it in the same tool list and is described identically.

`chats.list` is the worst of the read handlers because it carries no marker at
all: an empty array with `count: 0` is byte-identical to the answer for an
account that genuinely has no chats. The `limit` it echoes back implies the
limit was applied to a result set.

`actions.escalate` is the worst in kind rather than degree: it mints a
**fresh UUID** and hands it to the caller as `escalation_token`. A token is an
identifier an operator quotes, correlates and follows up on. The
`dispatched: false` field is honest, but a caller that stores the token has
stored a handle to nothing.

## Why it matters

Every one of these is advertised as an MCP tool, and the descriptions promise
the behaviour rather than disclosing the stub:

- `chats.list` — "List known chats (optionally filtered by kind/limit)."
- `messages.list` — "List recent messages, optionally filtered by peer."
- `media.info` — "Return metadata for a media-ref token."
- `envelope.send` — "Send a DOT/1 envelope file as a message."
- `actions.escalate` — "Dispatch an escalation to a target (e.g. oncall) with
  a reason."

The consumer of an MCP tool is an agent. An agent that calls `chats.list` and
receives `{"chats": [], "count": 0}` concludes the account has no chats, and
will say so. The skill documentation reinforces it: `assets/skills/wa-monitor.md`
instructs the agent to call `chats.list` first and then iterate its results,
and its troubleshooting table has an entry for "`chats.list` huge (>10k)" —
a symptom that the stub can never produce.

This is the same defect class the tree has been closing elsewhere: a function
that returns a verdict it never reached. The difference is that these sit on
an advertised wire surface rather than inside a library.

## Measured since filing

### 1. The refusal already has a wire code

`crates/octo-whatsapp/src/ipc/protocol.rs` declares
`RpcErrorCode::Unimplemented = -32060`, documented as
"`CoordinatorAdmin::*` — `PlatformAdapterError::Unimplemented` (design line
642)". So making these handlers refuse needs **no new wire code**, and the
tree's "no new codes unless a genuinely new misbehaviour class" rule is not
engaged.

### 2. Refusing does not unregister anything

`RpcErrorCode::MethodNotFound = -32601` is what an unregistered method returns,
and the registry in `handlers/mod.rs` is what decides registration. A handler
that refuses with `Unimplemented` stays registered, stays in
`daemon.methods.list`, and keeps its place in the MCP tool list — so the change
is a refusal, not a removal, unless removal is chosen deliberately.

### 3. The advertisement is pinned by tests

`mcp_server.rs` asserts that these tools are advertised
(`messages_chats_media_tools_are_advertised`, and the Phase 4 tool list that
includes `actions.escalate`). Handler unit tests assert the stub shapes
directly — `media_info_returns_null_in_phase2` asserts `v["info"].is_null()`
and `v["phase"] == "phase2"`. So the stubs are not accidental leftovers; the
current behaviour is written down as expected in several places, and changing
it means changing those.

### 4. One neighbouring handler shows the honest pattern

`rules.reload` is also a Phase 4 stub, and it answers with an explicit
`"noop": true` field rather than a result shaped like a real one. The stub
marker is the difference between "I did this and here is the outcome" and
"I did not do this".

### 5. `capabilities` is not in this class

`capabilities` is the handler most likely to be mistaken for a member: it has
a static fallback branch for the no-adapter case. It is not. A platform's
limits are a property of the platform rather than of a query, so answering
from constants is an answer, not a verdict — and the handler prefers the bound
adapter's `capabilities()` whenever one exists. The fallback's numbers were
checked against `WhatsAppWebAdapter::capabilities()` and agree: 65,536-byte
payload ceiling, no fragmentation, no raw binary, encryption on, 100 MiB
upload, `application/octet-stream` only.

The one difference is that the adapter branch emits `max_fragment_size`
(`None`, from `Default`) while the static branch omits the key. Both read as
null to a JSON consumer, so this is a shape nit rather than a false claim.

The sweep for hardcoded constants reported as measurements elsewhere in the
crate found no other instance: `chats.list` above is the only response in the
tree that ships a literal `0` as a count.

### 6. Everywhere else in the tree, an unwired path refuses

A sweep for unwired paths across `crates/` found the opposite convention
almost without exception — the unimplemented thing returns an error rather
than a plausible answer:

- `octo-cli` `capability.rs` — "root secret derivation not wired; defer until
  substrate amendment lands", and `resolve_catalog()` returning "capability
  catalog backend not wired".
- `octo-adapter-telegram` `files.rs` — "file not locally available, download
  not yet implemented".
- `octo-matrix-onboard` `e2ee.rs` — both verify paths return an error naming
  what is missing and what to do instead.
- `octo-identity-resolver-node` — a dedicated `UnsupportedCode::RemoteBackendNotWired`
  discriminant, mapped to a protocol error with the message preserved.
- `quota-router-core` `py_bridge/factory.rs` — `UnsupportedProvider`.
- `quota-router-core` `proxy.rs` — HTTP `501 NOT_IMPLEMENTED` for the
  WebSocket realtime API.
- `quota-router-core` `auth/sso/saml.rs` — refuses an ECDSA signature it
  cannot verify rather than accepting it.

So the five handlers above are not following a house pattern of "ship the
shape and fill it in later"; they are the exceptions to a convention the rest
of the tree already follows. That makes item 1 below an alignment with
existing practice rather than a new policy — which leaves the advertisement
question as the only genuinely open one.

## What was done

All six refuse; the fifth handler named in the table above
(`envelope.send-native`) was added on inspection — it carried the same
`queued_for_phase2` claim as `envelope.send`.

- `envelope.send` / `envelope.send-native` — keep their pre-flight validation
  (params, peer shape, `DOT/` double-encode guard, size ceiling) and the mode
  selection, then refuse. The computed facts (`mode`, `wire_bytes`,
  `encoded_len`) travel in the refusal's `data`, so the documented RFC-0850
  §8.6 selection logic stays exercised and visible.
- `chats.list` / `messages.list` / `media.info` — refuse after params
  deserialization. `chats.list` no longer requires a bound adapter, because an
  unbound adapter is no longer the reason it cannot answer.
- `actions.escalate` — keeps the `target` / `reason` validation and refuses
  without minting a token.
- MCP tool descriptions, `wa-mcp.md`, and `wa-monitor.md` name the refusal.
  The `wa-monitor.md` chat-inventory workflow now builds the set from distinct
  `event.peer` values via `events.list` instead of calling `chats.list`.
- Handler unit tests and `it_media_info.rs` were updated to pin the refusal.
  The advertisement tests are unchanged: the tools are still listed.

No new wire code was introduced.

## Scope

1. Make the five handlers refuse rather than answer. `Unimplemented` is the
   existing code; the message should name what is missing so an operator can
   tell a stub from a failure.
2. Decide whether the MCP tool descriptors stay. A tool that always refuses is
   a tool an agent will keep calling; either the descriptor says the method is
   unimplemented, or the tool is dropped from `tools/list`. This is the
   decision the tree does not contain.
3. Correct the consumer-facing documentation that instructs agents to call
   `chats.list` and expects a large result.
4. Update the handler tests that pin the stub shapes, and the MCP advertisement
   tests if item 2 removes anything.

## Acceptance criteria

- No handler returns a success result describing work it did not do.
- `envelope.send` no longer reports a queued status for an envelope that was
  never queued.
- A caller can distinguish "not implemented" from "no results" without
  reading the source.
- The MCP tool list and the skill documentation do not promise behaviour the
  daemon does not have.
- No new wire code is introduced.

## Why this is filed rather than attempted

Item 1 is mechanical: the code exists, the tests are local, and nothing
consumes the stub shapes in production. Item 2 is the part that needs a
decision — whether an unimplemented method should remain advertised to agents,
and if so how it should describe itself. Removing the tools is a clean break
the pre-production tree permits, but it changes the MCP surface that other
work may be building against, and that is not derivable from the tree. The
measurement above is what makes the decision cheap: the refusal path already
exists, so the only open question is the advertisement.

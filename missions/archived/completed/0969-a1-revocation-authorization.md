---
name: 0969-a1-revocation-authorization
description: "CLOSED 2026-12-21 — RFC-0957-A2 specifies who may revoke (R1–R4a, R8) and allocates discriminator 0x1A to RevocationAuthority (R10), which RFC-0965's table records. The holder branch is enforced at the registry writer and a stranger's revoke writes no row; R2/R3 remain refused pending mission r2-and-r3-need-an-issuer-column-and-caveat-evaluation. Kept as the record of the 2026-10-12 gap in which no RFC stated who may invoke a revoke."
metadata:
  node_type: mission
  type: specification
  created: 2026-10-12T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0965
    - RFC-0957-A1
    - RFC-0957-A2
---

# Mission `0969-a1-revocation-authorization`

## Status

**Closed 2026-12-21 — superseded by RFC-0957-A2.** The specification this
mission was filed to request now exists, and the remaining implementation is
owned by the open mission
`missions/open/r2-and-r3-need-an-issuer-column-and-caveat-evaluation.md`.

- **The rule.** RFC-0957-A2 (Accepted 2026-12-18) §3.1 states who may revoke:
  R1 the holder, R2 the issuer, R3 a delegate, R4 nobody else, and R4a refuses
  an unevaluable branch; Rule R8 makes the authority check a precondition of the
  writer. §3.3 (R9/R10) defines the `RevocationAuthority` caveat, and RFC-0965
  records discriminator `0x1A` allocated to it.
- **The caveat.** `Caveat::RevocationAuthority` carries `cap_root_hash` and
  `expires_at_unix_ms` in `crates/octo-cap-macaroon/src/caveat/mod.rs`. No
  evaluator is registered, so a
  capability carrying it is refused fail-closed as
  `CaveatRefusal::EvaluatorNotFound` (R4a).
- **The enforcement.** `RevokeRequest` is a signed revocation record
  (`crates/octo-capability-issuer-node/src/handlers/revoke.rs`), and
  `HolderRegistry::revoke` checks authority before writing
  (`crates/octo-ident-storage/src/holder_registry.rs`). `check_authority`
  evaluates R1 through `identity_dids_equal_checked` and refuses R2 and R3 as
  `AuthorityNotEstablished`; a refusal writes no row. The refusal is covered by
  `a_revoke_by_a_stranger_is_refused`, `a_revoke_by_a_stranger_is_refused_and_writes_nothing`
  and `tv_0977_6_an_unauthorized_revoke_writes_no_row`.
- **What remains open.** The issuer column and `RevocationAuthority` evaluation
  (R2/R3), R4a's disposition and D7's clock question belong to mission
  `r2-and-r3-need-an-issuer-column-and-caveat-evaluation.md`. Propagation
  composition and D1/D6/D8/D12 remain with RFC-0957-A2's open conditions.

## The gap as it stood on 2026-10-12

Everything below describes the tree when this mission was filed and is kept as
history. On 2026-10-12 the capability issuer node revoked capabilities for real,
but nothing tied the signer to the capability being revoked, and no RFC stated
who may invoke a revoke. The rule the gap had been documented against — an
RFC-0965 `RevocationCaveat` — did not exist: RFC-0965 then contained zero
occurrences of "revocation", `0x1A` sat in its reserved range, and `Caveat` had
no revocation variant. The phantom citation appeared in
`missions/claimed/0871d-capability-issuer-node.md` (four places),
`missions/claimed/0871e-paid-query-caveat.md` (one), and the handler source.
Those citations were corrected on 2026-10-12.

At that time:

- **RFC-0957-A1** specified the mechanism (`revoke(cap_root_hash, clock)`,
  idempotent, writing `revoked_at_millis_unix`), and gave the Token Issuer the
  role authority "mint + revoke + register" — a role statement, not a request
  rule.
- **No RFC stated who may invoke a revoke.** Nothing at request level.
- **The open questions were:** who may revoke; what proves it; which
  discriminator; and whether revocation is monotonic across kinds. RFC-0957-A2
  answers the first three (§3.1, §3.3/R9–R10, RFC-0965's table); the
  cross-kind question remains unstated and unowned.

The original scope named an RFC amendment, discriminator allocation, a variant
plus evaluator, and handler enforcement with a refusal test. The RFC amendment
and allocation are done (RFC-0957-A2 R10, recorded in RFC-0965's table); the
variant exists without its evaluator (R4a makes that safe until the open mission
lands); and the handler enforces R1 with refusal tests. Out of scope then and
now: revocation sync across nodes, the revocation mechanism itself, and event
emission on revoke.

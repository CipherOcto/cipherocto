---
title: "RFC-0130: DCS Field Identifier Range (Amendment)"
status: Draft
version: 0.4.0
created: 2026-12-11
updated: 2026-12-11
authors:
  - CipherOcto Core Team
related:
  - RFC-0126 (Numeric): Deterministic Canonical Serialization
  - RFC-0127 (Numeric): DCS Blob Amendment
  - RFC-0201 (Storage): Binary Blob Type Support
  - RFC-0910 (Economics): Deterministic Pricing Table Registry
  - RFC-0976 (Networking): Derived Identity and the Gate
  - RFC-0983 (Networking): Authorized Writes to a DID Document
---

# RFC-0130: DCS Field Identifier Range (Amendment)

## Status

Draft (2026-12-11), v0.4.0.

> **Note:** This is an **in-place amendment** to RFC-0126. It does NOT renumber.
> It proposes to widen RFC-0126 §Struct's field-identifier range from
> `1-65535` to `0-65535`, and to give that range an enforcement point that
> RFC-0126 does not have: a serializer and a decoder MUST both refuse an
> identifier above `65535`. It changes **no byte sequence**. Every DCS
> encoding that conforms today encodes exactly the same bytes after this
> amendment as before it.

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

RFC-0126 §Struct states, twice, that field identifiers are `u32` in the range
`1-65535`. Before this amendment the upper bound was enforced nowhere in the
tree, and the lower bound is contradicted by shipped, byte-pinned code:
RFC-0976's
`identity_proof_body` uses identifiers `0, 1, 2, 3`, and the implementation in
`crates/octo-ident/src/derived_identity.rs` emits exactly those bytes.

The corpus is split, and neither half is a convention the corpus states:

| Body                  | Identifiers     | Where                                                                                                    |
| --------------------- | --------------- | -------------------------------------------------------------------------------------------------------- |
| `identity_proof_body` | `0, 1, 2, 3`    | RFC-0976 §`identity_proof_body`; `crates/octo-ident/src/derived_identity.rs`                             |
| Revocation record     | `1, 2, 3, 4, 5` | `crates/octo-protocol/src/revocation.rs`                                                                 |
| `document_body`       | `0` through `5` | RFC-0983 §`document_body`                                                                                |
| RFC-0126 §Struct      | `1-65535`       | `rfcs/accepted/numeric/0126-deterministic-serialization.md` — the two statements this amendment replaces |

An identifier is an opaque key into a schema, not an index into a declaration.
Nothing in the corpus treats `0` as "absent", and RFC-0126's own §Zero rule
says the opposite: zero is a value, not absence.

The corpus's own vocabulary does not settle it either way. RFC-0976 writes the
first field of `identity_proof_body` as `(0, dcs_serialize_bytes(purpose.as_bytes()))`
and comments it `# field index, then value`; RFC-0983 §`document_body` says each
field is encoded "at its declaration index" and starts that index at `0`. One
Accepted RFC and one Draft therefore call the identifier an **index**, and an
index starts at `0`. The one Accepted RFC that states the dispatcher's rule
most explicitly says the opposite: RFC-0127 §Change 13: Schema-Driven Dispatcher Requirement writes that "The
dispatcher does not use declaration index; it uses the wire field_id values to
locate each field's data." The corpus calls the identifier an index in one
place and denies it in another, so the word settles nothing and the base is
left application-defined.

This amendment therefore fixes the **bound**, not the **base**:

1. A field identifier MUST be an integer in `0..=65535`.
2. A serializer MUST refuse to emit an identifier above `65535`.
3. A decoder MUST refuse a wire identifier above `65535`, and MUST refuse a
   schema that declares one.
4. The identifier set is application-defined: it need not be contiguous, need
   not begin at `1`, and need not begin at `0`.

It also amends RFC-0127's schema-driven dispatcher, so that the dispatcher's
refusal of an out-of-range identifier precedes its schema lookup, and it adds
the error code `DCS_FIELD_ID_OUT_OF_RANGE` to the corpus's error-code table.

**This amendment does not remove the corpus's conflict on its own.** RFC-0126
is Accepted, and an agent cannot accept an RFC, so the sentence this amendment
replaces stands until a human promotes it. What this amendment does is state
the rule the tree implements, give the range an enforcement point, and name the
step that closes the conflict.

## Dependencies

**Requires:**

- RFC-0126 (Numeric): Deterministic Canonical Serialization — the RFC this
  amendment changes
- RFC-0127 (Numeric): DCS Blob Amendment — the schema-driven dispatcher and the
  error-code table this amendment changes
- RFC-0201 (Storage): Binary Blob Type Support — a second dispatcher and a
  second enumeration of the DCS error codes, both of which this amendment
  changes

**Required By:**

- None. No RFC depends on this amendment, and no RFC's status depends on it.
  RFC-0976 (Networking) and RFC-0983 (Networking) carry field identifiers
  inside the range this amendment states, so they are conformant under it and
  are not gated by it. An Accepted RFC cannot depend on a Draft, and this one
  changes no requirement of theirs.

**Optional:**

- RFC-0910 (Economics): Deterministic Pricing Table Registry — its pricing
  table carries field identifiers `1` through `8`, inside the range, and is
  therefore conformant under this amendment.

> No new dependency is introduced. This amendment changes a bound, adds a
> refusal, and adds a row to an error-code table; it introduces no component and
> no wire format.

## Motivation

### The conflict, measured

RFC-0126 §Struct states:

> Field identifiers are u32 (1-65535).

and repeats it as a bullet:

> Field identifiers: u32_be (1-65535)

RFC-0976 §`identity_proof_body` declares four fields whose identifiers are
`0, 1, 2, 3`. The landed implementation emits those four identifiers as four
big-endian `u32`s, and RFC-0976's TV-0976-6 pins the resulting bytes.

An implementation that conforms to RFC-0126 as written MUST refuse an
identifier of `0`. An implementation that conforms to RFC-0976 MUST emit one.
Both cannot be satisfied at once, so the corpus holds two mutually exclusive
conformance requirements for a single body, and an implementation that picks
either one fails the other.

### Why the range was unenforced

The range was a sentence in an RFC. Before this amendment no code in the tree
read it: the DCS serializer in `determin/src/dcs.rs` wrote whatever `u32` it
was handed, and the identifier is a `u32` on the wire, so `65536` was
representable and would have been emitted without complaint. A bound that
nothing checks is not a bound. §Enforcement point states where the bound is
enforced now.

### Why the lower bound should move, not the shipped bytes

The alternative to widening the range is to renumber the bodies that use `0`.
That would change the bytes of a shipped, byte-pinned Accepted RFC's body, and
the bytes of every body derived from it. Widening the range changes no bytes
at all: the identifier is still a four-byte big-endian `u32`, and every
identifier that conforms today encodes identically after the amendment.

The tree's own §Zero rule supports the move:

> Zero rule: zero is a value, not absence. `u16` `0` is `0x0000`, `u32` `0` is `0x00000000`, and `u64` `0` is eight zero bytes. A zero integer is distinct from an absent field: a field that is not present is not serialized at all, and a decoder MUST NOT interpret a zero-encoded integer as "field absent".

A zero **identifier** is the same kind of value as a zero **integer**: a
distinguishable, ordinary key.

### What this amendment does not decide

It does not decide that `0` is the base every schema uses, and it does not
require a schema to renumber itself. The revocation record's `1..=5` and the
derived-identity body's `0..=3` are both conformant under this amendment, and
they are conformant **together**, in the same corpus, at the same time.

## Specification

### Amendment 1 — the range (RFC-0126 §Struct)

RFC-0126 §Struct is amended as follows. The two statements

> Field identifiers are u32 (1-65535).

and

> Field identifiers: u32_be (1-65535)

are replaced by

> Field identifiers: u32_be (0-65535).

The encoding is unchanged: an identifier is a four-byte big-endian unsigned
integer, with no length prefix and no other framing.

### Amendment 2 — the refusal (RFC-0126 §Struct)

A conforming implementation MUST enforce the bound on both sides.

- A **serializer** MUST refuse to emit a field identifier above `65535`. The
  refusal is a hard error, not a truncation and not a wrap: an identifier of
  `65536` MUST NOT be emitted as `0`.
- A **decoder** MUST refuse a wire field identifier above `65535`. The refusal
  precedes any schema lookup, so an identifier that is out of range is
  refused as out of range rather than as unknown.
- A **schema** that declares an identifier above `65535` is invalid, and a
  decoder given such a schema MUST refuse it.

The error is `DCS_FIELD_ID_OUT_OF_RANGE`. It is a fatal error: the
implementation MUST NOT continue with the remaining fields, and MUST NOT
report the body as partially decoded.

### Amendment 3 — the base is application-defined

A struct's identifiers are a set chosen by the schema's author. That set:

- need not be contiguous (`1, 3, 5` is conformant);
- need not begin at `1` (`0, 1, 2` is conformant);
- need not begin at `0` (`1, 2, 3` is conformant);
- MUST NOT contain an identifier above `65535`;
- MAY contain `0`, which carries no special meaning.

**This amendment does not state the wire order.** RFC-0126 §Struct says a
struct's fields are serialized in **declared order**, and RFC-0127 §Change 13: Schema-Driven Dispatcher Requirement
says the wire order is **strictly ascending field-identifier order** and that
the dispatcher locates a field's data by the wire's identifier rather than by a
declaration index. The two rules
agree for every schema whose identifiers ascend in declaration order, which is
every schema the tree ships, and they disagree for a schema whose identifiers
do not. RFC-0201 resolves that disagreement inside its own layer by
rejecting a schema whose field identifiers do not ascend, and this amendment
does the same thing nowhere: it leaves the disagreement where the corpus
leaves it. That disagreement predates this amendment, and this amendment does not
decide it: it changes the set of admissible identifiers, not the order in
which they are written.

### Amendment 4 — the dispatcher's range test

RFC-0127's schema-driven dispatcher is amended as follows.

- The dispatcher MUST test a wire field identifier against the bound **before**
  it compares that identifier with the schema's. An identifier above `65535` is
  refused as out of range, and never as a mismatch.
- The dispatcher MUST refuse a schema that declares an identifier above
  `65535`, before it reads any byte of the wire.

The error table in RFC-0127 §Change 7: Error Handling Table is amended in the
same way as Amendment 5: the row `DCS_INVALID_STRUCT` covers a wire field
identifier that does not match the schema's, and that row now applies to
identifiers **inside** the bound only.

### Amendment 5 — the error code

Two error-code tables gain one row each: RFC-0126 §DCS Serialization Errors,
and the error-handling table in RFC-0127 §Change 7: Error Handling Table,
which supersedes it. RFC-0201's own enumeration is amended by Amendment 6.

| Error                       | Condition                                                                                                                                                                                                |
| --------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `DCS_FIELD_ID_OUT_OF_RANGE` | A field identifier above `65535`, whether it is read from the wire or declared by a schema. The refusal precedes any schema lookup, so an out-of-range identifier is never reported as an unknown field. |

The refusal is fatal: the implementation MUST NOT continue with the remaining
fields, and MUST NOT report the body as partially decoded.

The tree spells the same refusal in two vocabularies:
`DcsError::FieldIdOutOfRange` in `determin/src/dcs.rs`, and
`ProtocolError::FieldIdOutOfRange` in `crates/octo-protocol/src/error.rs` for
the protocol layer's own decoder of a struct body. `DCS_FIELD_ID_OUT_OF_RANGE`
is the specification's name for the error code, and the two Rust variants are
the implementations' names for it. Both are distinguishable from a mismatch: a
decoder that reports an out-of-range identifier as an unknown field has not
carried the refusal.

### Amendment 6 — the second dispatcher and the second error set (RFC-0201)

RFC-0201 states the DCS error codes in full and closes the set:

> the full set of DCS error codes is: DCS_INVALID_BOOL, DCS_INVALID_SCALE, DCS_NON_CANONICAL, DCS_OVERFLOW, DCS_INVALID_UTF8, DCS_STRING_LENGTH_OVERFLOW, DCS_INVALID_STRING, DCS_INVALID_BLOB, DCS_BLOB_LENGTH_OVERFLOW, DCS_INVALID_STRUCT, DCS_TRAILING_BYTES, DCS_RECURSION_LIMIT_EXCEEDED. Implementations MUST implement all twelve.

That enumeration becomes thirteen, with `DCS_FIELD_ID_OUT_OF_RANGE` added, and
the requirement becomes thirteen codes rather than twelve.

RFC-0201's `dispatch_struct` compares the wire field identifier with the
schema's and reports a difference as `DCS_INVALID_STRUCT`, with no range test.
It is amended as Amendment 4 amends RFC-0127's dispatcher: the dispatcher MUST
test a wire field identifier against the bound **before** it compares that
identifier with the schema's.

**The schema side of the duty belongs to the layer RFC-0201 designates, and
that layer is not the dispatcher.** RFC-0201 states that "Schema validity is
enforced at schema registration time via `validate_schema()`. `dispatch_struct`
assumes a valid schema", and its `validate_schema` is where the corpus already
settles the analogous question of ascending identifiers. This amendment
therefore amends `validate_schema`, not the dispatcher: a schema that declares
a field identifier above `65535` MUST be refused at registration time, with
`DCS_FIELD_ID_OUT_OF_RANGE`, before any schema is stored. The dispatcher's
own duty is the wire-side test above, and the dispatcher's "assumes a valid
schema" rule stands unchanged — a schema that reached the dispatcher with an
out-of-range identifier could not have been registered.

RFC-0201's `serialize_struct` writes a field identifier without a range test
either. Amendment 2's serializer duty applies to it unchanged: an
implementation MUST refuse to write an identifier above the bound, and MUST
NOT truncate or wrap it.

RFC-0201's `validate_schema` is amended as follows. It refuses a schema that
declares a field identifier above `65535`, and it refuses one whose identifiers
do not ascend, and both refusals are `DCS_FIELD_ID_OUT_OF_RANGE` and
`DCS_INVALID_STRUCT` respectively, returned before the schema is stored.

An out-of-range identifier is therefore refused as out of range in every
dispatcher the corpus specifies, and never as a mismatch.

### Conformance

- **No byte changes.** Every DCS encoding that conforms today encodes
  identically after this amendment. RFC-0976's TV-0976-6 pins the bytes of a
  body whose first identifier is `0`; those bytes are unchanged.
- **RFC-0976's body is conformant under this amendment.** Its
  `identity_proof_body` uses `0..=3`, all within `0..=65535`.
- **RFC-0983's body is conformant under this amendment.** Its `document_body`
  uses `0..=5`, all within `0..=65535`.
- **The revocation record is conformant under this amendment.** Its identifiers
  are `1..=5`.
- **RFC-0126's probe is unchanged.** Its struct entry uses identifiers `1, 2,
3`, and its expected digest is unchanged.
- **Two bodies are NOT conformant under RFC-0126 as it stands.** RFC-0976's
  body and RFC-0983's body carry identifier `0`, which RFC-0126's own range
  forbids. That is the conflict this amendment exists to remove, and it is not
  removed until this amendment is accepted. Until then the corpus holds two
  rules for one object, and an implementation that reads RFC-0126 alone refuses
  a body the tree signs.

### Enforcement point

The reference implementation is `determin/src/dcs.rs`:

- `dcs_serialize_struct` returns `Result<Vec<u8>, DcsError>` and returns
  `DcsError::FieldIdOutOfRange` for an identifier above `65535`.
- `dcs_deserialize_struct` returns `DcsError::FieldIdOutOfRange` for a wire
  identifier above `65535` and for a schema that declares one.
- `DCS_MAX_FIELD_ID` is the bound, `65535`.

A serializer that cannot refuse is not conformant under Amendment 2, so the
serializer's signature carries the refusal rather than leaving it to a
caller's discipline.

The tree implements **no** type dispatch: `dcs_deserialize_struct` compares
identifiers and does not decode a field's value, so RFC-0127's dispatcher
pseudocode is specified but not implemented here. Amendment 4 therefore binds
RFC-0127's dispatcher, and the tree's own decoder carries the same rule in
the form Amendment 2 states.

## Test Vectors

Each vector states the identifier, the input, and the required outcome.

| TV        | Identifier                         | Input                                   | Required outcome                                                                                              |
| --------- | ---------------------------------- | --------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| TV-0130-1 | `0`                                | one field, value `u32(42)`              | encoded as `00 00 00 00 00 00 00 2a` — eight bytes, the identifier then the value                             |
| TV-0130-2 | `65535`                            | one field, value `u32(1)`               | encoded as `00 00 ff ff 00 00 00 01` — the maximum is inclusive                                               |
| TV-0130-3 | `65536`                            | one field, value `u32(1)`               | refused: `DCS_FIELD_ID_OUT_OF_RANGE`, nothing encoded                                                         |
| TV-0130-4 | `65536` on the wire                | four bytes `00 01 00 00`                | refused: `DCS_FIELD_ID_OUT_OF_RANGE`, before any schema lookup                                                |
| TV-0130-5 | `65536` in the schema              | an empty input                          | refused: `DCS_FIELD_ID_OUT_OF_RANGE`                                                                          |
| TV-0130-6 | `0` on the wire                    | four bytes `00 00 00 00`                | accepted: the identifier is an ordinary key, not an absence marker                                            |
| TV-0130-7 | `0..=3`                            | RFC-0976's `identity_proof_body`        | encoded bytes unchanged from before this amendment; TV-0976-6 still holds                                     |
| TV-0130-8 | `1..=5`                            | the revocation record's canonical bytes | encoded bytes unchanged from before this amendment                                                            |
| TV-0130-9 | `65536` on the wire, schema id `1` | four bytes `00 01 00 00`                | refused: `DCS_FIELD_ID_OUT_OF_RANGE`, and not as an unknown field — the range test precedes the schema lookup |

## Alternatives Considered

| Alternative                                            | Why it was not chosen                                                                                                                                                                                                        |
| ------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Keep `1-65535` and renumber RFC-0976's body to `1..=4` | Changes the bytes of a shipped, byte-pinned Accepted RFC's body and of everything derived from it. The change is strictly larger than the problem, and it buys nothing: the corpus never needed a one-based base.            |
| Keep `1-65535` and leave the range unenforced          | Leaves two Accepted RFCs in mutual conflict, and leaves the `u32` width able to carry a value the RFC forbids. A bound nothing checks is not a bound.                                                                        |
| Reserve `0` as a sentinel for "no field"               | No part of the corpus reads a zero identifier as an absence marker, the schema-driven dispatcher looks identifiers up by key, and RFC-0126's §Zero rule says zero is a value. A sentinel with no reader is not a constraint. |
| Reduce the identifier width to one byte                | Changes the encoding of every struct in the tree, for a bound the corpus has never approached.                                                                                                                               |
| Require one base corpus-wide                           | The corpus is split between `0..=3` and `1..=5`, and both are shipped. Choosing a base would change shipped bytes; the base is the schema author's business, and the bound is the specification's business.                  |

## Compatibility

| Surface                              | Before                   | After                               |
| ------------------------------------ | ------------------------ | ----------------------------------- |
| Field identifier encoding            | `u32_be`, four bytes     | `u32_be`, four bytes — unchanged    |
| Permitted identifier range           | `1-65535` (unenforced)   | `0-65535` (enforced)                |
| RFC-0976 `identity_proof_body` bytes | identifiers `0, 1, 2, 3` | unchanged                           |
| Revocation record bytes              | identifiers `1..=5`      | unchanged                           |
| RFC-0983 `document_body` bytes       | identifiers `0..=5`      | unchanged                           |
| DCS struct serializer signature      | returns `Vec<u8>`        | returns `Result<Vec<u8>, DcsError>` |
| New error code                       | —                        | `DCS_FIELD_ID_OUT_OF_RANGE`         |

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.4.0   | 2026-12-11 | (Current) The Summary's count of the documents that call the field identifier an index is corrected: one Accepted RFC and one Draft call it an index, and RFC-0127 §Change 13: Schema-Driven Dispatcher Requirement states that the dispatcher does not use declaration index. The Summary's table row no longer calls RFC-0126 §Struct a row. The Summary and §Motivation now say in the past tense that the upper bound was enforced nowhere before this amendment, which the shipped code and §Enforcement point contradict in the present tense. Amendment 6 is corrected: RFC-0201 states that schema validity is enforced at registration time through `validate_schema` and that the dispatcher assumes a valid schema, so the schema-side duty is placed on `validate_schema`, beside the ascending-identifier rule the corpus already settles there, and the dispatcher's own duty remains the wire-side test.                                                                                                                             |
| 0.3.0   | 2026-12-11 | Amendment 6 added: RFC-0201 states the DCS error codes in full and closes the set at twelve, and its own `dispatch_struct` compares the wire field identifier with the schema's with no range test, so an implementer reading RFC-0201 alone has no code to return for an out-of-range identifier and reports one as a struct mismatch. The enumeration becomes thirteen codes with `DCS_FIELD_ID_OUT_OF_RANGE` added, and RFC-0201's dispatcher is amended the way Amendment 4 amends RFC-0127's. RFC-0201 is added to the Requires list. The decoder's schema check is now a separate pass over the whole schema, so a schema whose last identifier is out of range is refused before any byte of the wire is read, on the same terms as one whose first is.                                                                                                                                                                                                                                      |
| 0.2.0   | 2026-12-11 | Amendment 4 added: RFC-0127's schema-driven dispatcher MUST test a wire field identifier against the bound before it compares it with the schema's, so an out-of-range identifier is refused as out of range and not as a mismatch. Amendment 5 added: the corpus's error-code table gains the row `DCS_FIELD_ID_OUT_OF_RANGE`, and RFC-0127's `DCS_INVALID_STRUCT` row is narrowed to identifiers inside the bound. Amendment 3 narrowed: the amendment no longer restates the wire order, and states that RFC-0126's declared order and RFC-0127's ascending-identifier order disagree for a schema whose identifiers do not ascend, which this amendment does not decide. The conformance statements are now qualified: the two bodies carrying identifier 0 are conformant under this amendment and NOT conformant under RFC-0126 as it stands. The dependency list no longer claims RFC-0976 and RFC-0983 depend on this amendment, which they cannot, because an Accepted RFC cannot depend on a Draft. |
| 0.1.0   | 2026-12-11 | Initial draft. Widens RFC-0126 §Struct's field-identifier range from `1-65535` to `0-65535`; requires a serializer and a decoder to refuse an identifier above `65535` with `DCS_FIELD_ID_OUT_OF_RANGE`; states that the identifier set is application-defined and need not be contiguous or begin at `1`; records that the change moves no bytes.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |

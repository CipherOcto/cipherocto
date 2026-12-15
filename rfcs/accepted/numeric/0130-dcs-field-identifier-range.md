---
title: "RFC-0130: DCS Field Identifier Range (Amendment)"
status: Accepted
version: 0.11.0
created: 2026-12-11
updated: 2026-12-15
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

Accepted (2026-12-15), v0.11.0.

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
RFC-0126's serializer pseudocode changes from an infallible byte vector to a
`Result` carrying the refusal, RFC-0126's unknown-field rule and RFC-0127's
mismatch rule are narrowed to identifiers inside the bound, and RFC-0201's
`serialize_struct`, `validate_schema` and the prose describing them are amended
to match. The RFC-0127 and RFC-0201 dispatcher pseudocode is amended to carry
the wire-side range test, and RFC-0127's schema-side check recurses into
nested struct schemas.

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
- A **schema** that declares an identifier above `65535` — including every
  nested struct schema it contains — is invalid. It MUST be refused before any
  byte of the wire is read: at schema-registration time by `validate_schema`
  where the corpus provides one (RFC-0201, Amendment 6), and otherwise by the
  decoder.

The error is `DCS_FIELD_ID_OUT_OF_RANGE`. It is a fatal error: the
implementation MUST NOT continue with the remaining fields, and MUST NOT
report the body as partially decoded.

RFC-0126 §Struct's serializer pseudocode is amended to carry that refusal. Its
signature changes from the infallible `serialize_struct(fields: &[Field]) -> Vec<u8>`
to a `Result`, so the refusal is part of the return type a caller must handle:

```text
serialize_struct(fields: &[Field]) -> Result<Vec<u8>, DcsError> {
    let mut result = Vec::new();
    for field in fields {
        if field.id > 65535 {
            return Err(DCS_FIELD_ID_OUT_OF_RANGE);
        }
        result.extend(u32_be(field.id));         // field identifier
        result.extend(serialize_value(field.value)); // serialized value
    }
    Ok(result)
}
```

RFC-0127 §Change 2: Bytes (Raw) Section Renamed to Blob carries a note about serializer return types that this amendment makes stale. It states:

> **Result return type note (MED-1):** `serialize_blob` is the first DCS serialization function to return `Result<Vec<u8>, DcsError>`. Other serialization functions in RFC-0126 (`serialize_i128`, `serialize_dqa`, etc.) return `Vec<u8>` directly because their validity constraints are enforced at the type-system level (e.g., DQA canonical form guarantees a valid representation). The 4GB limit for Blob cannot be expressed as a type constraint -- it is a protocol enforcement -- so `serialize_blob` performs the check internally and returns an error rather than relying on the caller to pre-validate. This is consistent with the TRAP-before-serialize principle: the function itself is the last line of defense. `DcsError` is the same opaque error type used by all DCS error codes; the only possible error on the serialization path is `DCS_BLOB_LENGTH_OVERFLOW`.

It is amended to state that RFC-0126's `serialize_struct` also returns `Result<Vec<u8>, DcsError>`, carrying the range refusal in its return type, and that the possible errors on the serialization path are `DCS_BLOB_LENGTH_OVERFLOW` for Blob and `DCS_FIELD_ID_OUT_OF_RANGE` for Struct.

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
- The schema-side refusal happens before a wire byte is read: RFC-0201's
  `validate_schema` refuses such a schema at registration time (Amendment 6),
  so a valid-schema dispatcher never receives one; RFC-0127's `deserialize_struct`
  has no registration step, so the dispatcher itself MUST refuse a schema that
  declares an identifier above `65535` before it reads any byte of the wire. In
  neither case does an out-of-range schema identifier reach a field comparison.

RFC-0127 §Change 13: Schema-Driven Dispatcher Requirement pseudocode is amended
to carry the schema-side refusal before its field loop in `deserialize_struct`.
The check recurses through every container type RFC-0201's `validate_col_type`
recurses through — `Struct`, `Enum`, `Dvec`, `Dmat` and `Option` — so a nested
struct schema reached through any of them that declares an identifier above
`65535` is refused the same way, before any byte of the wire is read:

```text
const MAX_SCHEMA_DEPTH: usize = 64;

fn validate_schema_ids(schema: &StructSchema, depth: usize) -> Result<(), Err> {
    if depth >= MAX_SCHEMA_DEPTH { return Err(DCS_RECURSION_LIMIT_EXCEEDED); }
    for field in schema.fields {
        if field.id > 65535 { return Err(DCS_FIELD_ID_OUT_OF_RANGE); }
        validate_type_ids(field.type_, depth)?;
    }
    Ok(())
}

fn validate_type_ids(type_: &Type, depth: usize) -> Result<(), Err> {
    if depth >= MAX_SCHEMA_DEPTH { return Err(DCS_RECURSION_LIMIT_EXCEEDED); }
    match type_ {
        Type::Struct(inner) => validate_schema_ids(inner, depth + 1),
        Type::Enum(variants) => {
            for (_, variant_type) in variants { validate_type_ids(variant_type, depth + 1)?; }
            Ok(())
        }
        Type::Dvec(elem) => validate_type_ids(elem, depth + 1),
        Type::Dmat { elem_type, .. } => validate_type_ids(elem_type, depth + 1),
        Type::Option(inner) => validate_type_ids(inner, depth + 1),
        // All remaining variants are primitive leaf types (RFC-0201's
        // ColumnType::Bool, I128, Dqa, Dfp, BigInt, Text, Bytea) and carry no
        // nested schema. These five arms are exactly the variants RFC-0201's
        // validate_col_type recurses through, so no schema-carrying variant
        // falls into this arm.
        _ => Ok(()),
    }
}

fn deserialize_struct(input: &[u8], schema: &StructSchema, is_top_level: bool, depth: usize) -> Result<(&[u8], Value), Err> {
    if depth >= 64 { return Err(DCS_RECURSION_LIMIT_EXCEEDED); }
    validate_schema_ids(schema, 0)?;   // before any byte of the wire is read
    // the existing dispatcher continues here
}
```

The pre-pass recurses over the schema's values, not over wire input, so the
dispatcher's wire-progress termination invariant does not bound it. The
schema-side recursion therefore carries its own depth argument on every
recursive container step — each of the five container arms passes `depth + 1`,
not only the `Struct` arm — and both `validate_schema_ids` and `validate_type_ids`
check it at entry, refusing at `MAX_SCHEMA_DEPTH = 64` with
`DCS_RECURSION_LIMIT_EXCEEDED`. RFC-0201's schema model represents nested types
inline (`ColumnType::Struct(Vec<(u32, ColumnType)>)`, `Enum`, `Dvec`, `Dmat`,
`Option`), and the five container arms above are every variant its
`validate_col_type` recurses through, so a recursive type is inline nesting
that this depth bound terminates. A schema nested 64 container levels deep is
refused before any wire byte is read, whatever containers the nesting passes
through.

**The schema-side bound measures container nesting, not the dispatcher's
struct-frame depth.** RFC-0127's `depth` is incremented only when
`deserialize_field` recurses into a nested `Struct`, and its non-Struct arms
ignore it; RFC-0201's `dispatch_field` likewise passes `depth` unchanged
through `Option`, `Dvec`, `Dmat` and `Enum`. The pre-pass here instead
increments on every container arm, because every container is a recursion
frame of the pre-pass, so the two numbers count different things and the
schema-side bound is stricter for container-nested schemas. A schema with a
field of type `Option^64<u32>` has dispatcher struct-frame depth `0`, yet the
pre-pass refuses it at depth 64; a schema of 63 nested `Struct`s whose
innermost field is `Option<u32>` has struct-frame depth 63, inside RFC-0127's
dispatcher limit, yet its container depth is 64 and the pre-pass refuses it.
That refusal is this amendment's rule: `validate_schema` and RFC-0127's
`deserialize_struct` admit a schema only when its container nesting is below
64, and an implementation MUST NOT assume the dispatcher's frame limit admits
a schema whose container nesting reaches 64.

The error table in RFC-0127 §Change 7: Error Handling Table is amended in the
same way as Amendment 5: the row `DCS_INVALID_STRUCT` covers a wire field
identifier that does not match the schema's, and that row now applies to
identifiers **inside** the bound only. Its `DCS_RECURSION_LIMIT_EXCEEDED` row
defines the condition solely as dispatcher struct-frame depth:

> | DCS_RECURSION_LIMIT_EXCEEDED | Returned when `depth >= 64` in `deserialize_struct` (top-level call = depth 0). Maximum allowed is 63 nested levels below top-level (64 total struct deserialization frames). All conformant implementations use this exact threshold. |

It is amended to add the schema-side return site as a second condition,
separate from the dispatcher's frame count:

> **DCS_RECURSION_LIMIT_EXCEEDED** is also returned when schema-side validation
> finds a container nesting depth of 64 or more (`Struct`, `Enum`, `Dvec`,
> `Dmat` or `Option`), before any wire byte is read; this container-nesting
> count is independent of the dispatcher's struct-frame depth.

### Amendment 5 — the error code

Two error-code tables gain one row each: RFC-0126 §DCS Serialization Errors,
and the error-handling table in RFC-0127 §Change 7: Error Handling Table,
which supersedes it. RFC-0201's own enumeration is amended by Amendment 6.

| Error                       | Condition                                                                                                                                                                                                |
| --------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `DCS_FIELD_ID_OUT_OF_RANGE` | A field identifier above `65535`, whether it is read from the wire or declared by a schema. The refusal precedes any schema lookup, so an out-of-range identifier is never reported as an unknown field. |

The refusal is fatal: the implementation MUST NOT continue with the remaining
fields, and MUST NOT report the body as partially decoded.

RFC-0127 §Change 13: Schema-Driven Dispatcher Requirement, error-notation
paragraph, enumerates the error codes its pseudocode returns:

> **Error notation:** Pseudocode uses `return Err(ERROR_CODE)` for error returns. All error codes (`DCS_INVALID_STRING`, `DCS_STRING_LENGTH_OVERFLOW`, `DCS_INVALID_UTF8`, `DCS_INVALID_BLOB`, `DCS_BLOB_LENGTH_OVERFLOW`, `DCS_INVALID_STRUCT`, `DCS_TRAILING_BYTES`, `DCS_RECURSION_LIMIT_EXCEEDED`) denote deterministic error states that abort deserialization. Implementations MUST treat all error conditions as fatal.

It is amended to add `DCS_FIELD_ID_OUT_OF_RANGE` to that list, so the codes the
amended dispatcher pseudocode returns are the codes the paragraph enumerates.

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
the requirement becomes thirteen codes rather than twelve. The `DcsError` enum
block beneath that statement carries this variant list:

> ```rust
> pub enum DcsError {
>     DCS_INVALID_BOOL,
>     DCS_INVALID_SCALE,
>     DCS_NON_CANONICAL,
>     DCS_OVERFLOW,
>     DCS_INVALID_UTF8,
>     DCS_STRING_LENGTH_OVERFLOW,
>     DCS_INVALID_STRING,
>     DCS_INVALID_BLOB,
>     DCS_BLOB_LENGTH_OVERFLOW,
>     DCS_INVALID_STRUCT,
>     DCS_TRAILING_BYTES,
>     DCS_RECURSION_LIMIT_EXCEEDED,
> }
> ```

and is amended to thirteen variants by adding `DCS_FIELD_ID_OUT_OF_RANGE`:

> ```rust
> pub enum DcsError {
>     DCS_INVALID_BOOL,
>     DCS_INVALID_SCALE,
>     DCS_NON_CANONICAL,
>     DCS_OVERFLOW,
>     DCS_INVALID_UTF8,
>     DCS_STRING_LENGTH_OVERFLOW,
>     DCS_INVALID_STRING,
>     DCS_INVALID_BLOB,
>     DCS_BLOB_LENGTH_OVERFLOW,
>     DCS_INVALID_STRUCT,
>     DCS_TRAILING_BYTES,
>     DCS_FIELD_ID_OUT_OF_RANGE,
>     DCS_RECURSION_LIMIT_EXCEEDED,
> }
> ```

The doc-comment above the enum that says "Implementations MUST implement all
twelve" and lists the codes is amended in the same way: it lists
`DCS_FIELD_ID_OUT_OF_RANGE` and says all thirteen.

RFC-0201's `dispatch_struct` compares the wire field identifier with the
schema's and reports a difference as `DCS_INVALID_STRUCT`, with no range test.
It is amended as Amendment 4 amends RFC-0127's dispatcher: the dispatcher MUST
test a wire field identifier against the bound **before** it compares that
identifier with the schema's. The pseudocode's comparison reads:

> ```text
> // Strict positional matching: wire field_id must match schema field_id
> if wire_field_id != *expected_id {
>     return Err(DCS_INVALID_STRUCT); // field_id mismatch
> }
> ```

and is replaced by:

> ```text
> // RFC-0130: a wire identifier above the bound is refused before the comparison
> if wire_field_id > 65535 {
>     return Err(DCS_FIELD_ID_OUT_OF_RANGE);
> }
> // Strict positional matching: wire field_id must match schema field_id
> if wire_field_id != *expected_id {
>     return Err(DCS_INVALID_STRUCT); // field_id mismatch
> }
> ```

**The schema side of the duty belongs to the layer RFC-0201 designates, and
that layer is not the dispatcher.** RFC-0201 states that "Schema validity is
enforced at schema registration time via `validate_schema()`. `dispatch_struct`
assumes a valid schema", and its `validate_schema` is where the corpus already
settles the analogous question of ascending identifiers. This amendment
therefore amends `validate_schema`: a schema that declares a field identifier
above `65535` MUST be refused at registration time, with
`DCS_FIELD_ID_OUT_OF_RANGE`, before any schema is stored. The dispatcher's own
duty is the wire-side test above, and the dispatcher's "assumes a valid schema"
rule stands unchanged — a schema that reached the dispatcher with an
out-of-range identifier could not have been registered. RFC-0127's
`deserialize_struct` has no `validate_schema` of its own, so the decoder's
schema rule of Amendment 2 applies to it directly (Amendment 4).

RFC-0201's `validate_schema` is amended as follows. It refuses a schema that
declares a field identifier above `65535`, and it refuses one whose identifiers
do not ascend, and both refusals are `DCS_FIELD_ID_OUT_OF_RANGE` and
`DCS_INVALID_STRUCT` respectively, returned before the schema is stored. The
recursive type-walk also carries the same container-nesting depth bound as
Amendment 4: a schema nested 64 container levels deep is refused with
`DCS_RECURSION_LIMIT_EXCEEDED` before the schema is stored, because
`validate_schema` recurses over schema values and the dispatcher's
wire-progress invariant does not bound it either. This counts the validator's
own container nesting, not the dispatcher's struct-frame depth (Amendment 4
states the distinction and the refusal it produces).
The amended `validate_col_type_depth` carries `validate_col_type`'s arms with
`depth` threaded: every one of its five container arms — `Struct`, `Enum`,
`Dvec`, `Dmat` and `Option` — passes `depth + 1` to its recursive call and the
function checks `depth >= 64` at entry; its `Struct` arm re-enters
`validate_schema_depth(inner, depth + 1)`. Every other check `validate_col_type`
performs — duplicate variant ids, Dmat dimensions and element cap — is
unchanged. The pseudocode in RFC-0201's `validate_schema` gains the range test
before the ascending check and the depth bound at entry:

```text
pub fn validate_schema(schema: &[(u32, ColumnType)]) -> Result<(), DcsError> {
    validate_schema_depth(schema, 0)
}

fn validate_schema_depth(schema: &[(u32, ColumnType)], depth: usize) -> Result<(), DcsError> {
    if depth >= 64 {
        return Err(DCS_RECURSION_LIMIT_EXCEEDED);
    }
    for (field_id, _) in schema {
        if *field_id > 65535 {
            return Err(DCS_FIELD_ID_OUT_OF_RANGE);
        }
    }
    if !schema.windows(2).all(|w| w[0].0 < w[1].0) {
        return Err(DCS_INVALID_STRUCT);
    }
    for (_, col_type) in schema {
        validate_col_type_depth(col_type, depth)?;
    }
    Ok(())
}

fn validate_col_type_depth(col_type: &ColumnType, depth: usize) -> Result<(), DcsError> {
    if depth >= 64 {
        return Err(DCS_RECURSION_LIMIT_EXCEEDED);
    }
    match col_type {
        ColumnType::Struct(inner) => validate_schema_depth(inner, depth + 1)?,
        ColumnType::Enum(variants) => {
            for (_, variant_type) in variants {
                validate_col_type_depth(variant_type, depth + 1)?;
            }
        }
        ColumnType::Dvec(elem) => validate_col_type_depth(elem, depth + 1)?,
        ColumnType::Dmat { elem_type, .. } => validate_col_type_depth(elem_type, depth + 1)?,
        ColumnType::Option(inner) => validate_col_type_depth(inner, depth + 1)?,
        // primitive types need no recursive validation; all other
        // validate_col_type checks (duplicate variant ids, Dmat dimensions
        // and element cap) are retained unchanged
        _ => {}
    }
    Ok(())
}
```

RFC-0201's Dispatcher contract item 3 defines the dispatcher's own limit:

> 3. **Recursion depth limit**: If `depth >= 64`, return `DCS_RECURSION_LIMIT_EXCEEDED` per RFC-0127 Change 13. Each `dispatch_struct` call (one per Struct nesting level) increments depth by 1. The `dispatch_struct` guard runs once per frame; `dispatch_field` does not independently check the limit. A nesting depth of 0 (top-level) through 63 (63 nested levels below top) is allowed — 64 total frames.

It is amended to add that this is the dispatcher's struct-frame depth and is
counted separately from the schema-side container-nesting depth of
`validate_schema`: `validate_schema` returns `DCS_RECURSION_LIMIT_EXCEEDED` for
a schema whose container nesting is 64 or more before storing it, and a
dispatcher MUST NOT treat the struct-frame maximum as admitting a schema that
validation refuses.

The Implementation Phases bullet for `validate_schema` and the "Schema
Validation for Dynamic Schemas" paragraph are amended to match. The bullet
now returns `DCS_FIELD_ID_OUT_OF_RANGE` for a field identifier above `65535`
and `DCS_INVALID_STRUCT` for non-ascending identifiers, in addition to its
other refusals. The paragraph's statement that validation checks "that all
column types are known DCS types and that field_ids are strictly ascending" is
amended to add "and that every field identifier is in `0..=65535`".

RFC-0201's `serialize_struct` writes a field identifier without a range test.
Amendment 2's serializer duty applies to it unchanged: an implementation MUST
refuse to write an identifier above the bound, and MUST NOT truncate or wrap
it. The range test precedes the `schema_id != field_id` mismatch check in the
loop, so an out-of-range identifier returns `DCS_FIELD_ID_OUT_OF_RANGE` and
never `DCS_INVALID_STRUCT` when it also disagrees with the schema's identifier.
The loop's opening checks become:

```text
for ((schema_id, col_type), (field_id, value)) in schema.iter().zip(fields.iter()) {
    if field_id > 65535 {
        return Err(DCS_FIELD_ID_OUT_OF_RANGE);
    }
    if schema_id != field_id {
        return Err(DCS_INVALID_STRUCT);
    }
    result.extend_from_slice(&field_id.to_be_bytes());
    result.extend_from_slice(&serialize_value(value, col_type)?);
}
```

The "4GB boundary integration test" bullet in §Implementation Phases states
"All other DCS serializers return `Vec<u8>` directly; Blob is the first to
return `Result`." That sentence is amended: after this amendment the struct
serializer also carries a `Result`, because the range refusal is carried in its
return type (RFC-0126 §Struct and RFC-0201's `serialize_struct`).

An out-of-range identifier is therefore refused as out of range in every
dispatcher the corpus specifies, and never as a mismatch.

#### Amendment 7 — the unknown-field and mismatch rules

Two Accepted statements still direct a decoder to the older error for an
out-of-range identifier. Both are narrowed to identifiers inside the bound.

RFC-0126 §Struct states:

> **Deserialization is schema-driven.** The receiver MUST know the expected field sequence from the struct schema. A field_id not present in the schema MUST cause a TRAP(UNKNOWN_FIELD). Trailing bytes after the last expected field MUST cause a TRAP(TRAILING_DATA).

It is amended to:

> **Deserialization is schema-driven.** The receiver MUST know the expected field sequence from the struct schema. A field_id inside the bound (`0..=65535`) not present in the schema MUST cause a TRAP(UNKNOWN_FIELD). A wire field_id above `65535` MUST be refused as `DCS_FIELD_ID_OUT_OF_RANGE` before any schema lookup (Amendment 2). Trailing bytes after the last expected field MUST cause a TRAP(TRAILING_DATA).

RFC-0127 §Change 13: Schema-Driven Dispatcher Requirement carries this line in its dispatcher pseudocode:

> `if wire_field_id != field.id { return Err(DCS_INVALID_STRUCT); }  // field ID mismatch`

It is amended to test the bound first:

> `if wire_field_id > 65535 { return Err(DCS_FIELD_ID_OUT_OF_RANGE); }  // above the bound, before any schema lookup`
> `if wire_field_id != field.id { return Err(DCS_INVALID_STRUCT); }  // field ID mismatch`

RFC-0127 §Change 13: Schema-Driven Dispatcher Requirement carries this in its schema-evolution bullet:

> **Error code for unknown/missing fields (MED-2):** When a field ID mismatch is detected (wire field_id ≠ expected field_id), the dispatcher returns `DCS_INVALID_STRUCT`.

It is amended to add: "This rule covers a wire field_id inside the bound
(`0..=65535`). A wire field_id above `65535` is refused as
`DCS_FIELD_ID_OUT_OF_RANGE` before the comparison, and is not an unknown or
mismatched field." RFC-0127 §Change 7: Error Handling Table carries the `DCS_INVALID_STRUCT` row,
which is narrowed the same way (Amendment 4).

## Conformance

- **No byte changes.** Every DCS encoding that conforms today encodes
  identically after this amendment. RFC-0976's TV-0976-6 pins the bytes of a
  body whose first identifier is `0`; those bytes are unchanged.
- **RFC-0976's body is conformant under this amendment.** Its
  `identity_proof_body` uses `0..=3`, all within `0..=65535`.
- **RFC-0983's body is conformant under this amendment.** Its `document_body`
  uses `0..=5`, all within `0..=65535`.
- **The revocation record is conformant under this amendment.** Its canonical
  unsigned bytes use identifiers `1..=4`, and its full signed bytes add
  `signature` as identifier `5`.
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

Each vector states the identifier, the schema and wire input, and the required outcome.

| TV        | Identifier                         | Input                                                                                                                               | Required outcome                                                                                                                                                     |
| --------- | ---------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| TV-0130-1 | `0`                                | one field, value `u32(42)`                                                                                                          | encoded as `00 00 00 00 00 00 00 2a` — eight bytes, the identifier then the value                                                                                    |
| TV-0130-2 | `65535`                            | one field, value `u32(1)`                                                                                                           | encoded as `00 00 ff ff 00 00 00 01` — the maximum is inclusive                                                                                                      |
| TV-0130-3 | `65536`                            | one field, value `u32(1)`                                                                                                           | refused: `DCS_FIELD_ID_OUT_OF_RANGE`, nothing encoded                                                                                                                |
| TV-0130-4 | `65536` on the wire                | schema declares field `1` as `u32`; wire `00 01 00 00`                                                                              | refused: `DCS_FIELD_ID_OUT_OF_RANGE`, before any schema lookup                                                                                                       |
| TV-0130-5 | `65536` in the schema              | schema declares field `65536` as `u32`; empty wire                                                                                  | refused: `DCS_FIELD_ID_OUT_OF_RANGE`                                                                                                                                 |
| TV-0130-6 | `0` on the wire                    | schema declares field `0` as `u32`; wire `00 00 00 00 00 00 00 2a`                                                                  | accepted as `u32(42)`: the identifier is an ordinary key, not an absence marker                                                                                      |
| TV-0130-7 | `0..=3`                            | RFC-0976's `identity_proof_body`                                                                                                    | encoded bytes unchanged from before this amendment; TV-0976-6 still holds                                                                                            |
| TV-0130-8 | `1..=4` unsigned; `1..=5` signed   | the revocation record's canonical unsigned bytes (RFC-0957-A2 Rule R6, `signature` excluded) and its full signed bytes (`to_bytes`) | unsigned canonical encoding uses identifiers `1..=4`; the full signed record adds `signature` as identifier `5`; both encodings unchanged from before this amendment |
| TV-0130-9 | `65536` on the wire, schema id `1` | schema declares field `1` as `u32`; wire `00 01 00 00`                                                                              | refused: `DCS_FIELD_ID_OUT_OF_RANGE`, and not as an unknown field — the range test precedes the schema lookup                                                        |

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

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ------- | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.11.0  | 2026-12-15 | (Current) Round-7 review response. One Substantive finding is fixed. Amendment 4 now states that the schema-side bound measures container nesting (`Struct`, `Enum`, `Dvec`, `Dmat`, `Option`), not the dispatcher's struct-frame depth, gives the `Option^64<u32>` and 63-Struct-plus-Option examples, and no longer equates the two limits. Amendment 4 quotes and amends the RFC-0127 §Change 7: Error Handling Table row for `DCS_RECURSION_LIMIT_EXCEEDED` to add the schema-side return site; Amendment 6 quotes and amends RFC-0201's Dispatcher contract item 3 the same way.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 0.10.0  | 2026-12-15 | Round-6 review response. Two Substantive findings are fixed. Amendment 4's and Amendment 6's schema-side depth bounds now increment `depth` on every recursive container arm (`Struct`, `Enum`, `Dvec`, `Dmat` and `Option`) and check the bound at entry to each recursive function, so a schema nested through non-Struct containers is refused too; the fix record's closure breakdown is corrected to match its member list.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 0.9.0   | 2026-12-15 | Round-5 review response. Three Substantive findings are fixed. Amendment 2 now quotes RFC-0127 §Change 2: Bytes (Raw) Section Renamed to Blob's result-return-type note and amends it to match `serialize_struct`'s `Result` return and the second serialization error `DCS_FIELD_ID_OUT_OF_RANGE`. TV-0130-8 and §Conformance now distinguish the revocation record's canonical unsigned bytes (`1..=4`, RFC-0957-A2 Rule R6, `signature` excluded) from its full signed bytes (`1..=5`). Amendment 4's schema-side validation now carries a depth argument bounded at `MAX_SCHEMA_DEPTH = 64` (returning `DCS_RECURSION_LIMIT_EXCEEDED`), checked at entry to both recursive functions and incremented by every container arm (`Struct`, `Enum`, `Dvec`, `Dmat`, `Option`), and states that its five container arms are exactly the variants RFC-0201's `validate_col_type` recurses through, so the `_` arm holds only primitive leaf types. Amendment 6's `validate_schema` carries the same depth bound via `validate_schema_depth` and `validate_col_type_depth`, which increments `depth` on every container arm and checks it at entry, so the RFC-0201 schema-side walk is bounded on all container paths too. |
| 0.8.0   | 2026-12-15 | Round-4 review response. Four Substantive findings are fixed. Amendment 4's `validate_schema_ids` now recurses through every container type RFC-0201's `validate_col_type` recurses through — `Struct`, `Enum`, `Dvec`, `Dmat` and `Option` — not only `Type::Struct`. Amendment 6 now quotes RFC-0201's `DcsError` enum block and replaces it with thirteen variants including `DCS_FIELD_ID_OUT_OF_RANGE`, and amends the doc-comment's twelve-code requirement to thirteen. Amendment 6 also states that RFC-0201's `serialize_struct` range test precedes the `schema_id != field_id` mismatch check and replaces the loop's opening checks in pseudocode. Amendment 5 now quotes RFC-0127 §Change 13: Schema-Driven Dispatcher Requirement, error-notation paragraph and adds `DCS_FIELD_ID_OUT_OF_RANGE` to its list.                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.7.0   | 2026-12-15 | Round-3 review response. Two Substantive findings are fixed. Amendment 6 now quotes and replaces RFC-0201 `dispatch_struct`'s mismatch pseudocode with the wire bound test before the comparison, so an out-of-range wire identifier returns `DCS_FIELD_ID_OUT_OF_RANGE` and not `DCS_INVALID_STRUCT`. Amendment 4 now quotes and replaces RFC-0127 `deserialize_struct`'s schema-side refusal in pseudocode and defines it recursively over nested `Type::Struct(inner_schema)` schemas, matching RFC-0201's `validate_schema`; Amendment 2's schema bullet names that recursion. The Summary is updated.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 0.6.0   | 2026-12-15 | Round-2 review response. Four Substantive findings are fixed. Amendment 2 now amends RFC-0126 §Struct's `serialize_struct` pseudocode from an infallible `Vec<u8>` to `Result<Vec<u8>, DcsError>` carrying the refusal, matching the Compatibility table and the serializer MUST. Amendment 4 and Amendment 6 assign the schema-side range refusal consistently: `validate_schema` refuses an out-of-range schema at registration for RFC-0201, the dispatcher assumes a valid schema, and RFC-0127's `deserialize_struct` refuses such a schema itself because it has no registration step. Amendment 6 now also amends RFC-0201's `validate_schema` pseudocode, its Implementation Phases bullet and "Schema Validation for Dynamic Schemas" paragraph, its `serialize_struct` pseudocode, and the "All other DCS serializers return `Vec<u8>` directly" sentence. Amendment 7 is added: it narrows RFC-0126's unknown-field rule and RFC-0127's mismatch pseudocode and error-code bullet to identifiers inside the bound, so an out-of-range identifier is refused as `DCS_FIELD_ID_OUT_OF_RANGE` and never as unknown or mismatched. The Summary is updated to name the new amendments.                            |
| 0.5.0   | 2026-12-15 | Round-1 review response. TV-0130-4, TV-0130-5, TV-0130-6 and TV-0130-9 omitted the schema and field type, so their expected outcomes were defined only under an unstated assumption about the field's value bytes or the schema's presence: TV-0130-6 called a four-byte identifier-only body accepted, which no conformant full decoder accepts for a value-bearing field, and TV-0130-4 relied on a schema with at least one field without stating it. Each row now states the schema and the field type, and TV-0130-6 carries the complete eight-byte body and the decoded value. No rule, byte encoding or vector outcome changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 0.4.0   | 2026-12-11 | The Summary's count of the documents that call the field identifier an index is corrected: one Accepted RFC and one Draft call it an index, and RFC-0127 §Change 13: Schema-Driven Dispatcher Requirement states that the dispatcher does not use declaration index. The Summary's table row no longer calls RFC-0126 §Struct a row. The Summary and §Motivation now say in the past tense that the upper bound was enforced nowhere before this amendment, which the shipped code and §Enforcement point contradict in the present tense. Amendment 6 is corrected: RFC-0201 states that schema validity is enforced at registration time through `validate_schema` and that the dispatcher assumes a valid schema, so the schema-side duty is placed on `validate_schema`, beside the ascending-identifier rule the corpus already settles there, and the dispatcher's own duty remains the wire-side test.                                                                                                                                                                                                                                                                                                           |
| 0.3.0   | 2026-12-11 | Amendment 6 added: RFC-0201 states the DCS error codes in full and closes the set at twelve, and its own `dispatch_struct` compares the wire field identifier with the schema's with no range test, so an implementer reading RFC-0201 alone has no code to return for an out-of-range identifier and reports one as a struct mismatch. The enumeration becomes thirteen codes with `DCS_FIELD_ID_OUT_OF_RANGE` added, and RFC-0201's dispatcher is amended the way Amendment 4 amends RFC-0127's. RFC-0201 is added to the Requires list. The decoder's schema check is now a separate pass over the whole schema, so a schema whose last identifier is out of range is refused before any byte of the wire is read, on the same terms as one whose first is.                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| 0.2.0   | 2026-12-11 | Amendment 4 added: RFC-0127's schema-driven dispatcher MUST test a wire field identifier against the bound before it compares it with the schema's, so an out-of-range identifier is refused as out of range and not as a mismatch. Amendment 5 added: the corpus's error-code table gains the row `DCS_FIELD_ID_OUT_OF_RANGE`, and RFC-0127's `DCS_INVALID_STRUCT` row is narrowed to identifiers inside the bound. Amendment 3 narrowed: the amendment no longer restates the wire order, and states that RFC-0126's declared order and RFC-0127's ascending-identifier order disagree for a schema whose identifiers do not ascend, which this amendment does not decide. The conformance statements are now qualified: the two bodies carrying identifier 0 are conformant under this amendment and NOT conformant under RFC-0126 as it stands. The dependency list no longer claims RFC-0976 and RFC-0983 depend on this amendment, which they cannot, because an Accepted RFC cannot depend on a Draft.                                                                                                                                                                                                           |
| 0.1.0   | 2026-12-11 | Initial draft. Widens RFC-0126 §Struct's field-identifier range from `1-65535` to `0-65535`; requires a serializer and a decoder to refuse an identifier above `65535` with `DCS_FIELD_ID_OUT_OF_RANGE`; states that the identifier set is application-defined and need not be contiguous or begin at `1`; records that the change moves no bytes.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |

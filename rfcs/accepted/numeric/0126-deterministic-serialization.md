# RFC-0126 (Serialization): Deterministic Serialization

## Status

**Version:** 2.6.0 (2026-12-11)
**Status:** Accepted

> **Note:** This RFC defines canonical serialization formats for all protocol data structures to ensure bit-identical encoding across implementations. It covers both **binary serialization** (for numeric types) and **JSON serialization** (for structured data).

## Authors

- Primary Author: CipherOcto Team
- Contributing Reviewers: TBD

## Maintainers

- Lead Maintainer: TBD
- Technical Contact: TBD
- Repository: `rfcs/accepted/numeric/0126-deterministic-serialization.md`

## Dependencies

### Required RFCs

| RFC                | Relationship | Reason                                                                              |
| ------------------ | ------------ | ----------------------------------------------------------------------------------- |
| RFC-0104 (DFP)     | Required     | Defines DfpEncoding format                                                          |
| RFC-0105 (DQA)     | Required     | Defines DqaEncoding format, canonicalize rules, TRAP sentinel                       |
| RFC-0110 (BIGINT)  | Required     | Defines BigIntEncoding format                                                       |
| RFC-0111 (DECIMAL) | Required     | Defines 24-byte canonical numeric format, authoritative for TRAP sentinel encoding  |
| RFC-0112 (DVEC)    | Required     | Defines DVEC structure, ordering, and NumericScalar trait                           |
| RFC-0113 (DMAT)    | Required     | Defines DMAT structure, row-major ordering, supersedes RFC-0112 NumericScalar trait |

## Design Goals

1. **Determinism**: All types must serialize to identical bytes across implementations
2. **No Ambiguity**: Each numeric type uses distinct encoding to prevent Merkle hash collisions
3. **Efficiency**: Fixed-size encodings where possible for fast parsing
4. **Extensibility**: Version byte allows future format changes without breaking compatibility
5. **Validation**: All deserialized data validated for canonical form

## Motivation

### Why Serialization Matters

Currently serialization is implicitly assumed. Without a standard:

- **Hash mismatches** between implementations (different byte orderings)
- **Proof verification failures** (inconsistent encoding)
- **Cross-language compatibility bugs** (endianness, padding, struct layout)
- **JSON variability** (key ordering, whitespace, number formatting)

### The Merkle Hash Ambiguity Problem

If multiple numeric types use the same encoding format, a Merkle tree cannot distinguish between them:

```
Example: DQA(1.0) vs BIGINT(1)
If both encode to identical bytes, their Merkle hashes are identical.
This breaks consensus state verification.
```

**Solution**: Each type uses a distinct encoding format.

## Summary

This RFC defines three complementary serialization systems:

### Part 1: Binary Serialization (Numeric Types)

For consensus-critical numeric types:

| Encoding       | Authoritative RFC | Type              | Size        |
| -------------- | ----------------- | ----------------- | ----------- |
| I128Encoding   | RFC-0110          | Integer           | 16 bytes    |
| BigIntEncoding | RFC-0110          | Arbitrary Integer | 8-520 bytes |
| DqaEncoding    | RFC-0105          | Decimal           | 16 bytes    |
| DfpEncoding    | RFC-0104          | Floating-Point    | 24 bytes    |

### Part 2: JSON Serialization (Structured Data)

For non-consensus data that requires deterministic representation (e.g., API metadata, configuration), this RFC defines canonical JSON serialization rules.

### Part 3: Deterministic Canonical Serialization (DCS)

For cross-language, consensus-critical serialization of primitive and composite types. DCS provides:

- Canonical encoding (exactly one valid byte representation)
- Deterministic ordering (struct fields declared order, arrays by index, matrices row-major)
- TRAP-before-serialize semantics (invalid inputs cannot be serialized)
- Merkle-committed verification probe for cross-implementation verification

## Part 1: Binary Serialization (Numeric Types)

### Overview

```
┌─────────────────────────────────────────────┐
│           Numeric Encoding Types              │
├─────────────────────────────────────────────┤
│ I128Encoding   → i128 (16 bytes, BE)      │
│ BigIntEncoding → Arbitrary Integer         │
│                 (variable, 8-520 bytes)    │
│ DqaEncoding    → Decimal (16 bytes, BE)   │
│ DfpEncoding    → Floating-Point (24 bytes)│
└─────────────────────────────────────────────┘
```

### Encoding Reference

#### I128Encoding

- **Authoritative RFC**: RFC-0110 (§I128Encoding)
- **Size**: 16 bytes
- **Format**: i128 two's complement, big-endian
- **Version**: Embedded in first byte (for BIGINT), implicit for raw i128

#### BigIntEncoding

- **Authoritative RFC**: RFC-0110 (§Canonical Byte Format)
- **Size**: 8-520 bytes (variable)
- **Format**: `[version:1][sign:1][reserved:2][num_limbs:1][reserved:3][limbs:n*8]`
- **Version**: Byte 0 (0x01 = current)

#### DqaEncoding

- **Authoritative RFC**: RFC-0105 (§DqaEncoding)
- **Size**: 16 bytes
- **Format**: `[value:8][scale:1][reserved:7]`
- **Version**: Implicit v1

#### DfpEncoding

- **Authoritative RFC**: RFC-0104 (§DfpEncoding)
- **Size**: 24 bytes
- **Format**: `[mantissa:16][exponent:4][class_sign:4]`
- **class_sign bit layout**: `[class:8][sign:8][reserved:16]`
  - class (bits 24-31): 0=Normal, 1=Infinity, 2=NaN, 3=Zero
  - sign (bits 16-23): 0=positive, 1=negative
  - reserved (bits 0-15): MUST be 0x0000
- **Version**: Implicit v1

### Cross-Type Ambiguity Prevention

Each type's encoding is structurally distinct, preventing Merkle hash collisions:

| Type A   | Type B    | Encoding Difference                                                                   |
| -------- | --------- | ------------------------------------------------------------------------------------- |
| DQA(1.0) | BIGINT(1) | DQA: 16 bytes total (8 value + 1 scale + 7 reserved); BIGINT: variable header + limbs |
| DFP(1.0) | BIGINT(1) | DFP: 24 bytes with class_sign; BIGINT: variable header + limbs                        |
| DQA(1)   | I128(1)   | DQA: 16 bytes total with scale field; I128: 16 bytes raw                              |

### Version Byte Handling

| Type   | Version          | Notes                                 |
| ------ | ---------------- | ------------------------------------- |
| I128   | None (implicit)  | Fixed 16-byte format                  |
| BIGINT | Byte 0 = version | Currently 0x01; unknown versions TRAP |
| DQA    | None (implicit)  | Fixed 16-byte format                  |
| DFP    | None (implicit)  | Fixed 24-byte format                  |

**BIGINT Exception:** Variable-length limb array requires version byte for future extensibility. Fixed-size types (I128, DQA, DFP) do not need versioning.

### Endianness

**Wire Format:** All multi-byte integers use big-endian (network byte order).

**Host Memory:** This is independent of host CPU endianness. Implementations MUST:

- Use `to_be_bytes()` / `from_be_bytes()` for serialization
- NOT use `memcpy` to copy struct memory directly
- NOT assume host memory layout matches wire format

**Cross-Platform:** Serialization output must be identical on little-endian and big-endian hosts.

## Part 2: JSON Serialization (Structured Data)

### Overview

For structured data (non-consensus) that requires deterministic representation (e.g., API metadata, configuration), this RFC defines canonical JSON serialization rules.

### JSON Allowed Contexts

JSON serialization (Part 2) is allowed in:

| Context              | Example       | Notes                   |
| -------------------- | ------------- | ----------------------- |
| API request/response | REST, GraphQL | Non-consensus           |
| Configuration files  | config.json   | Non-consensus           |
| Cross-chain messages | Bridge events | Verify per-chain format |
| Oracle data feeds    | Price feeds   | Must verify format      |

JSON serialization is FORBIDDEN in:

| Context              | Reason                     |
| -------------------- | -------------------------- |
| Consensus state      | Use Part 1 binary encoding |
| Merkle tree leaves   | Use DCS (Part 3)           |
| Cryptographic proofs | Use canonical binary       |

### Canonical JSON Rules

#### 1. Field Ordering

- **Object keys** MUST be sorted lexicographically (ASCII order)
- **Array order** MUST be preserved as-is (no sorting)
- **Use BTreeMap** in implementations for automatic ordering

```
✓ {"a": 1, "b": 2}     // Correct: sorted keys
✗ {"b": 2, "a": 1}     // Incorrect: unsorted
```

#### 2. Number Formatting

- **Integers** MUST NOT have decimal points or exponents
- **Floating-point** MUST use lowercase `e` for exponents (if present)
- **No leading zeros** except for zero (0)
- **No unnecessary leading plus signs**

```
✓ 12345
✗ 012345
✗ +12345
✗ 1.2345e4
```

#### 3. Whitespace

- **No whitespace** inside JSON structures
- **No trailing whitespace**

```
✓ {"key":"value"}
✗ { "key" : "value" }
✗ {"key": "value" }
```

#### 4. String Encoding

- **UTF-8** only
- **Escape sequences** MUST use lowercase (e.g., `\n` not `\N`)
- **Control characters** MUST be escaped
- **No unnecessary escapes** (e.g., `\/` is allowed but `/` is preferred)

```
✓ "hello\nworld"
✗ "hello\nworld" (uppercase N)
```

#### 5. Null vs Empty

- **Empty array**: `[]`
- **Empty object**: `{}`
- **Null** MUST be the literal string `null` (not `undefined` or omitted)

```
✓ {"field": null}
✗ {"field": ""}
```

### Example: Canonical JSON Serialization

#### Input (unspecified order)

```json
{
  "metadata": {
    "created_at": 1234567890,
    "name": "test"
  },
  "enabled": true,
  "tags": ["a", "c", "b"]
}
```

#### Canonical Output

<!-- prettier-ignore -->
```json
{"enabled":true,"metadata":{"created_at":1234567890,"name":"test"},"tags":["a","c","b"]}
```

### Implementation Guidelines

```rust
use std::collections::BTreeMap;

fn canonical_json_encode<T: Serialize>(value: &T) -> String {
    // Use BTreeMap for automatic key ordering
    // Serialize with compact formatting (no whitespace)
    // Use lowercase escape sequences
}

fn verify_canonical(json: &str) -> bool {
    // Parse and re-serialize, compare results
    // Check key ordering, whitespace, number format
}
```

## Part 3: Deterministic Canonical Serialization (DCS)

### Overview

DCS provides a canonical, deterministic serialization format for all protocol data structures used in consensus-critical contexts. Unlike Parts 1 and 2 which focus on numeric type encoding, DCS defines serialization rules for **all** primitive and composite types with cross-language determinism guarantees.

### Core Principles (NON-NEGOTIABLE)

1. **Canonical Encoding**: Every serializable value has exactly one valid byte representation. No alternative encodings allowed.

2. **Deterministic Ordering**:
   - Struct fields: **declared order** (not alphabetical, not sorted)
   - Arrays: **index order** (element 0, then 1, then 2...)
   - Matrices: **row-major order** (RFC-0113)

3. **Length Prefixing**: All variable-length types use `u32_be` for length prefix.

4. **Big-Endian Encoding**: All integers use big-endian byte order.

5. **No Floating-Point**: Floating-point types (f32, f64) are **FORBIDDEN** in DCS. DFP is excluded from this rule for encoding verification purposes (see Entry 15).

6. **TRAP-Before-Serialize**: Invalid inputs (overflow, NaN, invalid states) **MUST NOT** be serialized. Instead, they TRAP before serialization is attempted.

### Primitive Type Encodings

| Type   | Format                        | Size     |
| ------ | ----------------------------- | -------- |
| `u8`   | raw byte                      | 1 byte   |
| `u16`  | big-endian u16                | 2 bytes  |
| `u32`  | big-endian u32                | 4 bytes  |
| `u64`  | big-endian u64                | 8 bytes  |
| `i128` | big-endian two's complement   | 16 bytes |
| `bool` | `0x00` = false, `0x01` = true | 1 byte   |
| `TRAP` | `0xFF` sentinel               | 1 byte   |

> **Bool TRAP**: Only `0x00` and `0x01` are valid. Any other byte value TRAPs before serialization.

#### Fixed-Width Unsigned Integers (u16, u32, u64)

DCS provides three fixed-width unsigned integer primitives so that a protocol field can express an integer without widening to the 16-byte `i128` encoding.

```
 serialize_u16(value: u16) -> Vec<u8> {
     value.to_be_bytes()  // 2 bytes, big-endian
 }

 serialize_u32(value: u32) -> Vec<u8> {
     value.to_be_bytes()  // 4 bytes, big-endian
 }

 serialize_u64(value: u64) -> Vec<u8> {
     value.to_be_bytes()  // 8 bytes, big-endian
 }
```

- **Fixed width, big-endian, no length prefix.** `u16` is exactly 2 bytes, `u32` exactly 4 bytes, `u64` exactly 8 bytes, most-significant byte first (Core Principle 4). No length prefix is emitted and no variable-length form exists. An implementer MUST NOT encode these primitives little-endian.
- **Canonical form**: a fixed-width integer has exactly one valid byte representation — its full-width big-endian value. There is no length prefix, no leading-zero stripping, and no padded alternative to normalize, so an encoding with two valid forms does not exist and none can be produced. A decoder MUST read exactly the declared width; if fewer than the declared width bytes remain in the input, the decoder MUST TRAP(SHORT_READ) rather than zero-extending, right-aligning, or returning a partial value.
- **Zero rule**: zero is a value, not absence. `u16` `0` is `0x0000`, `u32` `0` is `0x00000000`, and `u64` `0` is eight zero bytes. A zero integer is distinct from an absent field: a field that is not present is not serialized at all, and a decoder MUST NOT interpret a zero-encoded integer as "field absent". Protocols in which zero carries meaning (for example RFC-0985 and RFC-0855, where a zero value means unlimited in one field and permanent in another) depend on this distinction.
- **No signed counterparts**: DCS defines no `i16`, `i32`, or `i64` primitive. Signed values continue to use the 16-byte `i128` encoding (RFC-0110), and the enum integer-payload rule below is unchanged: enum integer payloads MUST still use the 16-byte `i128` big-endian encoding.
- **Existing encodings unchanged**: this subsection states the `u32` encoding that the length prefixes (Core Principle 3) and struct field identifiers already use. No byte sequence specified elsewhere in this RFC decodes differently as a result of this subsection.
- Type context comes from the struct schema, as it does for Option: a `u16`, `u32`, or `u64` value is unambiguous only within a typed container whose schema declares the width. Bare concatenation of differently-typed primitives is prohibited for the same reason bare Option concatenation is.

### Composite Serialization

#### String

```
 serialize_string(s: &str) -> Vec<u8> {
     let utf8_bytes = s.as_bytes();
     u32_be(utf8_bytes.len()) || utf8_bytes
 }
```

- UTF-8 encoding required
- Length prefix is byte count, not character count
- **Maximum length**: 1MB (2²⁰ bytes) for all string serialization
- **TRAP**: If length > 1MB, TRAP(LENGTH_OVERFLOW)
- Error code `DCS_LENGTH_OVERFLOW` fires when length exceeds 1MB

#### Bytes (Raw)

```
 serialize_bytes(data: &[u8]) -> Vec<u8> {
     u32_be(data.len()) || data
 }
```

#### Option<T>

```
 serialize_option_none() -> Vec<u8> {
     [0x00]  // 1 byte: 0x00 indicates None
 }

 serialize_option_some(payload: &[u8]) -> Vec<u8> {
     [0x01] || payload  // 1 byte: 0x01 indicates Some, followed by serialized payload
 }
```

**Type Context Requirement:** Option serialization MUST be within a typed container.

`Option<DQA>::None` and `Option<STRING>::None` both encode as `0x00`. This is safe when:

1. The Option is a field within a struct with explicit type context
2. OR the Option is the top-level serialized value with type context implied by protocol

**Unsafe scenarios:**

- Concatenating `Option<DQA>::None || Option<STRING>::None` produces ambiguous bytes
- This is prohibited unless additional type tags are added

**Recommendation:** Always use Option within typed structs. Do not concatenate bare Option values.

#### Enum (Tagged Union)

```
 serialize_enum(tag: u8, payload: &[u8]) -> Vec<u8> {
     [tag] || payload  // 1 byte tag, followed by serialized payload
 }
```

- Tag values: 0-255
- Payload serialization depends on variant
- **Integer payloads**: MUST use i128 big-endian encoding (16 bytes). This ensures consistent size for all integer variants and prevents ambiguity between different integer widths (u8 vs u32 vs i128).
- **Composite payloads** (DVEC, DMAT, String, Option): Serialize per their respective rules in this RFC.

#### Struct

Structs serialize fields in **declared order** (Core Principle 2). Field identifiers are u32 (1-65535). The struct schema (field names and types) is application-defined; wire format contains only field_id + serialized_value.

```
 serialize_struct(fields: &[Field]) -> Vec<u8> {
     let mut result = Vec::new();
     for field in fields {
         result.extend(u32_be(field.id));         // field identifier
         result.extend(serialize_value(field.value)); // serialized value
     }
     result
 }
```

- Field identifiers: u32_be (1-65535)
- Field order: **declared order** (not alphabetical, not hash-sorted)
- No field names in wire format — only numeric field_id
- Type context must come from struct schema definition
- **Deserialization is schema-driven.** The receiver MUST know the expected field sequence from the struct schema. A field_id not present in the schema MUST cause a TRAP(UNKNOWN_FIELD). Trailing bytes after the last expected field MUST cause a TRAP(TRAILING_DATA).

**Example struct:**

```rust
struct Person {
    id: u32,      // field_id = 1
    name: String,  // field_id = 2
    balance: DQA   // field_id = 3
}
// Declared order: id(1), name(2), balance(3)
// Wire format: u32_be(1)||u32_be(42) || u32_be(2)||serialize_string("alice") || u32_be(3)||serialize_dqa(DQA(1, 0))
```

#### DVEC (Deterministic Vector)

```
 serialize_dvec<T: Serialize>(elements: &[T]) -> Vec<u8> {
     let mut result = u32_be(elements.len());  // length prefix
     for element in elements {
         result.extend(serialize(element));  // index order
     }
     result
 }
```

- Length prefix: u32_be (number of elements)
- Elements serialized in index order (0, 1, 2...)
- Per RFC-0112: DVEC ordering is by index

**Length Prefix Contexts:**

- Production wire format: `u32_be(elements.len())` — supports up to 2³²-1 elements
- Production limit: N ≤ 64 (per RFC-0112 §Production Limitations)
- Note: RFC-0112's verification probe uses a compact 1-byte length encoding internally, but this is probe-specific and not a DCS serialization rule.

#### DMAT (Deterministic Matrix)

**DMAT Ordering Invariant (per RFC-0113):**

The data array MUST be in row-major order. Serialization assumes:

- element(i, j) = data[i * cols + j]
- Row 0: elements 0 to cols-1
- Row 1: elements cols to 2*cols-1
- etc.

**Input Validation:** If input data is not in row-major order, the caller MUST reorder before serialization, or TRAP with ORDER_ERROR.

```
 serialize_dmat<T: Serialize>(rows: usize, cols: usize, elements: &[T]) -> Vec<u8> {
     let mut result = Vec::new();
     result.extend(u32_be(rows));     // rows count
     result.extend(u32_be(cols));     // columns count
     // Row-major traversal: elements[0..cols] is row 0, elements[cols..2*cols] is row 1, etc.
     for element in elements {
         result.extend(serialize(element));
     }
     result
 }
```

- Per RFC-0113: Row-major layout (elements stored row by row)
- Index formula: `element(i, j) = elements[i * cols + j]`

### DQA Serialization (per RFC-0105)

**CRITICAL: SQL Storage vs Consensus Serialization**

RFC-0105 defines two distinct contexts:

| Context                   | Canonicalization    | Reference                            |
| ------------------------- | ------------------- | ------------------------------------ |
| Consensus/state hashing   | MUST canonicalize   | RFC-0126 §serialize_dqa              |
| SQL column storage        | Retain column scale | RFC-0105 §SQL Column Scale Semantics |
| VM intermediate registers | MAY defer           | RFC-0105 §Lazy Canonicalization      |

**SQL Storage Rule:** Values stored in SQL columns retain the column's declared scale, NOT the canonical form. A value like `1.200000` with column scale 6 is stored as `{value: 1200000, scale: 6}`, not canonicalized to `{value: 12, scale: 1}`.

**Consensus Serialization Rule:** Before serialization for state hashing or Merkle computation, DQA values MUST be canonicalized per RFC-0105 §Canonical Representation.

Implementations MUST NOT canonicalize SQL column values before storage.

```
 serialize_dqa(value: i64, scale: u8) -> Vec<u8> {
     // CRITICAL: Canonicalize BEFORE serialization
     let (canon_value, canon_scale) = canonicalize_dqa(value, scale);

     let mut result = Vec::new();
     // value: 8 bytes, big-endian two's complement (per RFC-0105 DqaEncoding)
     result.extend(canon_value.to_be_bytes());
     // scale: 1 byte
     result.push(canon_scale);
     // reserved: 7 bytes (must be zero)
     result.extend([0u8; 7]);

     result
 }

 canonicalize_dqa(value: i64, scale: u8) -> (i64, u8) {
     // Per RFC-0105 §Canonical Representation
     if value == 0 {
         return (0, 0);
     }
     // Strip trailing zeros
     let mut v = value;
     let mut s = scale;
     while v % 10 == 0 && s > 0 {
         v /= 10;
         s -= 1;
     }
     (v, s)
 }
```

**TRAP Conditions:**

- `scale > 18`: TRAP(INVALID_SCALE)
- Trailing zeros in non-zero value: MUST canonicalize before serialization
- Value does not fit in i64 after canonicalization: TRAP(OVERFLOW)
- **CRITICAL**: The value field is explicitly **i64** (8 bytes signed). Values outside the range [-2^63, 2^63-1] MUST TRAP before serialization. Implementations using a wider type (e.g., i128) in memory MUST validate the value fits in i64 before encoding.

### TRAP Sentinel Serialization

**TRAP Sentinel Definitions (Cross-RFC Reference)**

| Context                              | Type      | TRAP Encoding                                                                                                                         | Reference                       |
| ------------------------------------ | --------- | ------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------- |
| Numeric operations (DQA, DVEC, DMAT) | Scalar    | 24-byte per RFC-0111 §Canonical Byte Format: `[version:1=0x01][reserved:3=0x00][scale:1=0xFF][reserved:3=0x00][mantissa:16=i64::MIN]` | RFC-0111 §Canonical Byte Format |
| Non-numeric DCS (bool, enum tags)    | Primitive | 1-byte: `0xFF`                                                                                                                        | RFC-0126                        |

> **Note**: TRAP values should not reach serialization. They TRAP at the point of detection. The TRAP sentinel is used only in probe encodings where an operation's result is an error state.

**Numeric TRAP Encoding (RFC-0111 §Canonical Byte Format):**

The authoritative numeric TRAP format is defined in RFC-0111 §Canonical Byte Format (24 bytes):

```
┌─────────────────────────────────────────────────────────────┐
│ Byte 0: Version (0x01)                                     │
│ Bytes 1-3: Reserved (MUST be 0x00)                        │
│ Byte 4: Scale (0xFF for TRAP indicator)                   │
│ Bytes 5-7: Reserved (MUST be 0x00)                        │
│ Bytes 8-23: Mantissa (i128 big-endian, two's complement)  │
│   For TRAP: mantissa = i64::MIN (0x8000000000000000)      │
│   sign-extended to i128: upper 8 bytes = 0xFF, lower 8 bytes = i64::MIN (0x80…00) │
└─────────────────────────────────────────────────────────────┘
```

**Rust pseudocode:**

```
 serialize_trap_numeric() -> Vec<u8> {
     // 24-byte format per RFC-0111 §Canonical Byte Format
     let mut result = Vec::with_capacity(24);
     result.push(0x01);                                      // version
     result.extend([0u8; 3]);                               // reserved
     result.push(0xFF);                                      // scale (TRAP indicator)
     result.extend([0u8; 3]);                               // reserved
     // mantissa: i64::MIN cast to i128, then to BE bytes (sign-extended)
     let mantissa_i128: i128 = i64::MIN as i128;
     result.extend(&mantissa_i128.to_be_bytes());           // 16-byte signed i128
     result
 }
```

**Byte layout (24 bytes):**

```
0x01 0x00 0x00 0x00 0xFF 0x00 0x00 0x00 0xFF 0xFF 0xFF 0xFF 0xFF 0xFF 0xFF 0xFF 0x80 0x00 0x00 0x00 0x00 0x00 0x00 0x00
^^^  ^^^^^^^^^^^^^^^^^  ^^^  ^^^^^^^^^^^^^^^^^  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
ver  reserved          scale reserved          mantissa upper (8 bytes = 0xFF)            mantissa lower = i64::MIN (0x80...00)
```

**BIGINT TRAP Note:** RFC-0110 does not define a serialized BIGINT TRAP sentinel. Operations that overflow or have invalid inputs TRAP at the point of detection — they do not produce a serialized value. The `0xDEAD...` notation in RFC-0110's probe entries indicates "expected result is TRAP", not a serialized encoding.

**Non-Numeric TRAP Encoding (RFC-0126):**

```
 serialize_trap_primitive() -> Vec<u8> {
     [0xFF]  // 1 byte: TRAP sentinel for bool, enum tags
 }
```

#### Bool Deserialization

**Valid values:** Only `0x00` (false) and `0x01` (true) are valid.

**Deserialization behavior for invalid values:**

- Upon receiving `0xFF` or any other byte ≠ `0x00` or `0x01`:
  - MUST TRAP immediately (deterministic failure)
  - No partial deserialization, no error return
- This applies to all bool fields in composite types

**TRAP vs Error:** Bool deserialization always TRAPs on invalid input. There is no error return distinction.

### Verification Probe

DCS includes a 17-entry Merkle-committed verification probe for cross-implementation verification.

**Probe Scope:** The DCS verification probe verifies **encoding determinism only** — that all implementations produce bit-identical serializations for given input values. It does not verify arithmetic determinism. Arithmetic correctness is verified by each numeric type's own probe (RFC-0105 for DQA, RFC-0110 for BIGINT, RFC-0104 for DFP).

**Scheduling:** Implementations SHOULD verify the DCS probe root at node startup. Periodic re-verification aligns with the numeric RFC probe schedules defined in RFC-0110.

#### Probe Entry Format

Each entry is serialized as a leaf in a Merkle tree:

```
leaf = SHA256(0x00 || entry_data)        // Domain-separated leaf hash
internal = SHA256(0x01 || left || right) // Domain-separated internal node
root = MerkleRoot(leaf_0, leaf_1, ..., leaf_15)
```

**Domain Separation**: Per RFC 6962 (Certificate Transparency), leaf and internal node hashes use domain separation to prevent second-preimage attacks. The byte prefixes `0x00` and `0x01` ensure that a valid internal node cannot be crafted to also be a valid leaf.

#### Probe Entries

| Index | Type   | Description                   | Input                                         | Expected Serialization                          |
| ----- | ------ | ----------------------------- | --------------------------------------------- | ----------------------------------------------- |
| 0     | DQA    | Positive canonicalization     | `DQA(1000, 3)` → canonicalize → `DQA(1, 0)`   | 8 bytes value + 1 byte scale + 7 bytes reserved |
| 1     | DQA    | Negative canonicalization     | `DQA(-5000, 4)` → canonicalize → `DQA(-5, 1)` | 8 bytes value + 1 byte scale + 7 bytes reserved |
| 2     | DVEC   | Length + index ordering       | `[1, 2, 3]`                                   | `0x00000003` + 3× DQA elements                  |
| 3     | DMAT   | Row-major traversal           | `[[1, 2], [3, 4]]` (2×2)                      | rows + cols + 4× DQA elements                   |
| 4     | String | UTF-8 encoding                | `"hello"`                                     | `0x00000005` + UTF-8 bytes                      |
| 5     | Option | None                          | `None`                                        | `0x00`                                          |
| 6     | Option | Some(true)                    | `Some(true)`                                  | `0x01` + `0x01`                                 |
| 7     | Enum   | Tagged variant (i128 payload) | `Variant2(42)`                                | `0x02` + i128 encoding of 42 (16 bytes)         |
| 8     | Bool   | True                          | `true`                                        | `0x01`                                          |
| 9     | Bool   | False                         | `false`                                       | `0x00`                                          |
| 10    | TRAP   | Numeric (24-byte)             | Numeric TRAP                                  | 24 bytes per RFC-0112                           |
| 11    | TRAP   | Bool (1-byte)                 | Invalid bool `0xFF`                           | `0xFF` (TRAP sentinel)                          |
| 12    | I128   | Positive                      | `42`                                          | 16 bytes big-endian                             |
| 13    | I128   | Negative                      | `-42`                                         | 16 bytes big-endian                             |
| 14    | BIGINT | Positive                      | `42`                                          | RFC-0110 BigIntEncoding (16 bytes)              |
| 15    | DFP    | Positive Normal               | `42.0`                                        | RFC-0104 DfpEncoding (24 bytes)                 |

**Note:** Entry 4 (DMAT column-major) was removed because serialization output is indistinguishable for valid row-major input. DMAT input validation ensures data is stored row-major per RFC-0113.

#### Merkle Root Computation

```
fn merkle_root(leaves: Vec<Vec<u8>>) -> [u8; 32] {
    // Domain-separated Merkle tree per RFC 6962
    // Leaf hash: SHA256(0x00 || entry_data)
    // Internal hash: SHA256(0x01 || left_hash || right_hash)
    let mut current_level: Vec<[u8; 32]> = leaves
        .iter()
        .map(|entry| sha256([0x00].iter().chain(entry).copied().collect::<Vec<u8>>()))
        .collect();

    while current_level.len() > 1 {
        let mut next_level = Vec::new();
        for pair in current_level.chunks(2) {
            if pair.len() == 2 {
                // Internal node: SHA256(0x01 || left || right)
                let mut data = vec![0x01];
                data.extend_from_slice(&pair[0]);
                data.extend_from_slice(&pair[1]);
                next_level.push(sha256(data));
            } else {
                // Duplicate last element for odd leaf count
                let mut data = vec![0x01];
                data.extend_from_slice(&pair[0]);
                data.extend_from_slice(&pair[0]);
                next_level.push(sha256(data));
            }
        }
        current_level = next_level;
    }
    current_level[0]
}
```

> **Published Merkle Root:** `2ed91a62f96f11151cd9211cf90aff36efc16c69d3ef910f4201592095abdaca` (17-entry probe)

#### Probe Entry Details

**Entry 0: DQA Canonicalization (Positive)**

- Input: `DQA(1000, 3)`
- Canonicalize: `1000 × 10^-3 = 1.0 → DQA(1, 0)` (strip trailing zeros)
- Serialize: `value=1 (8 bytes BE per RFC-0105) || scale=0 || reserved=7 bytes zero`

**Entry 1: DQA Canonicalization (Negative)**

- Input: `DQA(-5000, 4)`
- Canonicalize: `-5000 × 10^-4 = -0.5 → DQA(-5, 1)` (strip trailing zeros: -5000→-500→-50→-5)
- Serialize: `value=-5 (8 bytes BE per RFC-0105) || scale=1 || reserved=7 bytes zero`

**Entry 2: DVEC Serialization**

- Input: `DVEC [DQA(1,0), DQA(2,0), DQA(3,0)]`
- Serialize: `length=3 (4 bytes) || DQA(1,0) || DQA(2,0) || DQA(3,0)`

**Entry 3: DMAT Serialization (Row-Major)**

- Input: `DMAT 2×2 [[DQA(1,0), DQA(2,0)], [DQA(3,0), DQA(4,0)]]`
- Layout: `[1, 2, 3, 4]` (row 0: [1,2], row 1: [3,4])
- Serialize: `rows=2 (4 bytes) || cols=2 (4 bytes) || DQA(1,0) || DQA(2,0) || DQA(3,0) || DQA(4,0)`

**Entry 4: String Serialization**

- Input: `"hello"`
- UTF-8: `[0x68, 0x65, 0x6C, 0x6C, 0x6F]`
- Serialize: `length=5 (4 bytes) || UTF-8 bytes`

**Entry 5: Option::None**

- Serialize: `0x00`

**Entry 6: Option::Some(true)**

- Some: `0x01 || serialize(true)`
- Serialize: `0x01 || 0x01`

**Entry 7: Enum::Variant2(42)**

- Tag: `2`
- Payload: `serialize(42)` = i128 big-endian (16 bytes): `0x0000000000000000000000000000002A`
- Serialize: `0x02 || [16 bytes i128 encoding of 42]`

**Entry 8: Bool True**

- Serialize: `0x01`

**Entry 9: Bool False**

- Serialize: `0x00`

**Entry 10: Numeric TRAP (24-byte per RFC-0111)**

- Format: `[version:1=0x01][reserved:3=0x00][scale:1=0xFF][reserved:3=0x00][mantissa:16]`
- Mantissa: i64::MIN as signed i128 = -9223372036854775808 = `0xffffffffffffffff8000000000000000` (negative)
- Serialize: `0x01 0x00 0x00 0x00 0xFF 0x00 0x00 0x00 0x00...0x00 0x80...0x00`

**Entry 11: Bool TRAP (1-byte)**

- Input: `0xFF` (not 0x00 or 0x01)
- TRAP at validation, serialize TRAP sentinel
- Serialize: `0xFF`

**Entry 12: I128 Positive (42)**

- Format: 16 bytes big-endian two's complement
- Serialize: `0x0000000000000000000000000000002A`

**Entry 13: I128 Negative (-42)**

- Format: 16 bytes big-endian two's complement
- Serialize: `0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFD6`

**Entry 14: BIGINT Serialization (per RFC-0110)**

- Input: `BigInt(42)`
- Format: `[version:1][sign:1][reserved:2][num_limbs:1][reserved:3][limbs:n×8]`
- BigInt(42) = limbs=[42], sign=false, num_limbs=1
- Limbs are **little-endian** per RFC-0110: limb[0] = 42 = `0x2A` stored as `[0x2A, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]`
- Serialize: `0x01 || 0x00 || 0x00_00 || 0x01 || 0x00_00_00 || 0x2A_00_00_00_00_00_00_00`
- Total: 16 bytes

**Entry 15: DFP Serialization (per RFC-0104)**

- Input: `DFP(42.0)` = mantissa=42, exponent=0, class=Normal(0), sign=positive(0)
- Format: `[mantissa:16][exponent:4][class_sign:4]`
- DfpEncoding: `0x0000000000000000000000000000002A || 0x00000000 || 0x00000000`
- Total: 24 bytes
- **Note:** RFC-0104 §DfpEncoding defines `class=0` as Normal (not 1). Some RFC-0104 probe comments incorrectly label Normal as class=1, but the authoritative `from_dfp()` implementation maps Normal→0. RFC-0126 Entry 15 uses the correct class=0 encoding.

**Entry 16: Struct Serialization (Field Ordering)**

- Input: `struct Person { id: u32=42, name: String="alice", balance: DQA=1.0 }`
- Declared order: id (field_id=1), name (field_id=2), balance (field_id=3)
- Serialization:
  - field_id=1: `u32_be(1) || u32_be(42)` → `0x00000001 || 0x0000002A`
  - field_id=2: `u32_be(2) || serialize_string("alice")` → `0x00000002 || 0x00000005 || "alice"`
  - field_id=3: `u32_be(3) || serialize_dqa(DQA(1,0))` → `0x00000003 || 0x0000000000000001 || 0x00 || 0x00...07 reserved`
- Total wire format: `0x00000001 0x0000002A 0x00000002 0x00000005 0x616c696365 0x00000003 0x0000000000000001 0x00 0x000000000000000 00...`
- Total: 4 + 4 + 4 + 9 + 4 + 16 = 41 bytes
- **Key property tested:** Fields serialize in declared order (id, name, balance), not alphabetical or any other order.

### Cross-Language Determinism Guarantees

To ensure identical serialization across implementations:

1. **No Ambiguous Types**: Every type has explicit wire format
2. **Fixed Size Primitives**: All primitive sizes are platform-independent
3. **Explicit Ordering**: Struct field order is declaration order, not hash/sorted order
4. **No Pointers**: Serialization produces flat byte sequences, not pointer chains
5. **Validation Before Serialization**: Invalid states TRAP, cannot be serialized

### Implementation Checklist

- [ ] Serialize primitives (u8, u32, i128, bool)
- [ ] Serialize BIGINT with little-endian limbs (RFC-0110)
- [ ] Serialize DFP with DfpEncoding (RFC-0104)
- [ ] Serialize strings with UTF-8 validation
- [ ] Serialize Option types
- [ ] Serialize enums with tag dispatch
- [ ] Serialize DVEC with index ordering
- [ ] Serialize DMAT with row-major ordering
- [ ] Canonicalize DQA before serialization
- [ ] TRAP on invalid inputs before serialization
- [ ] Compute and verify Merkle probe root

### Relationship to Other RFCs

| RFC               | Relationship                                           |
| ----------------- | ------------------------------------------------------ |
| RFC-0104 (DFP)    | Decimal floating-point, DfpEncoding, deterministic NaN |
| RFC-0105 (DQA)    | Canonicalization rules, TRAP sentinel                  |
| RFC-0110 (BIGINT) | Integer structure, little-endian limbs, BigIntEncoding |
| RFC-0112 (DVEC)   | Vector structure, index ordering                       |
| RFC-0113 (DMAT)   | Matrix structure, row-major ordering                   |

## Error Handling

### Binary Serialization Errors

All serialization errors are fatal (TRAP). See authoritative RFCs for specific error codes:

| Error Domain  | Authoritative RFC |
| ------------- | ----------------- |
| BIGINT errors | RFC-0110          |
| DQA errors    | RFC-0105          |
| DFP errors    | RFC-0104          |

### JSON Serialization Errors

| Error                     | Condition                         |
| ------------------------- | --------------------------------- |
| JSON_INVALID_UTF8         | Input not valid UTF-8             |
| JSON_INVALID_NUMBER       | Number formatting violation       |
| JSON_KEY_ORDER_VIOLATION  | Keys not lexicographically sorted |
| JSON_WHITESPACE_VIOLATION | Extra whitespace detected         |

### DCS Serialization Errors

| Error               | Condition                                                                            |
| ------------------- | ------------------------------------------------------------------------------------ |
| DCS_INVALID_BOOL    | Bool value not 0x00 or 0x01                                                          |
| DCS_INVALID_SCALE   | DQA scale > 18                                                                       |
| DCS_NON_CANONICAL   | DQA value has trailing zeros (must canonicalize first)                               |
| DCS_OVERFLOW        | DQA value exceeds i64 range after canonicalization                                   |
| DCS_INVALID_UTF8    | String not valid UTF-8                                                               |
| DCS_LENGTH_OVERFLOW | String/Bytes length exceeds 2^32 - 1                                                 |
| DCS_SHORT_READ      | Fixed-width primitive (u16/u32/u64) decoded from fewer bytes than its declared width |

## Test Vectors

### Binary Serialization

Test vectors are defined in each authoritative RFC:

| Encoding       | Authoritative RFC        |
| -------------- | ------------------------ |
| I128Encoding   | RFC-0110 (§Test Vectors) |
| BigIntEncoding | RFC-0110 (§Test Vectors) |
| DqaEncoding    | RFC-0105 (§Test Vectors) |
| DfpEncoding    | RFC-0104 (§Test Vectors) |

### JSON Serialization

| Input             | Canonical Output                          |
| ----------------- | ----------------------------------------- |
| `{"b":2,"a":1}`   | `{"a":1,"b":2}`                           |
| `{"x":1e2}`       | `{"x":100}`                               |
| `{"x":+1}`        | `{"x":1}`                                 |
| `{"x":01}`        | ERROR                                     |
| `{"a":["b","a"]}` | `{"a":["b","a"]}` (array order preserved) |

## Security Considerations

### Binary Serialization

1. **Buffer Overflow**: Prevented by explicit length validation
2. **Canonical Form Violation**: TRAP on non-canonical input
3. **Version Rollback**: Unknown versions TRAP
4. **Endianness Confusion**: Explicit big-endian everywhere

### JSON Serialization

1. **Hash Manipulation**: Canonical form prevents different representations producing same hash
2. **Unicode Attacks**: Enforce UTF-8, normalize unicode escape sequences
3. **Number Precision**: Specify precision limits for floating-point in JSON
4. **Whitespace Injection**: Reject inputs with inconsistent whitespace

## Adversarial Review

### Review History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                        |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1.0     | 2026-03-16 | Initial draft with duplicated definitions                                                                                                                                                                                                                                                                                      |
| 1.1     | 2026-03-16 | Removed duplicated definitions, now references authoritative RFCs                                                                                                                                                                                                                                                              |
| 1.2     | 2026-03-16 | Added Part 2: JSON Serialization for RFC-0903 compatibility                                                                                                                                                                                                                                                                    |
| 2.0     | 2026-03-19 | Added Part 3: Deterministic Canonical Serialization (DCS), 9-entry Merkle probe                                                                                                                                                                                                                                                |
| 2.1     | 2026-03-19 | Adversarial review fixes: TRAP sentinel unification, DFP bit layout, SQL storage exception, probe expansion to 16 entries                                                                                                                                                                                                      |
| 2.2     | 2026-03-20 | CRIT-1/2/3/4 fix: probe count 16, TRAP 24-byte layout, DQA i64 explicit, enum i128 payload; HIGH-1/2/3/4/5 fix: JSON whitespace, BIGINT TRAP 12-byte, Merkle domain sep, string 1MB limit, DFP exception; MED-1/5 fix: known issues, Chinese char removed                                                                      |
| 2.3     | 2026-03-20 | CRIT-1 NEW: RFC-0111 added as required dependency; CRIT-2 NEW: Numeric TRAP corrected to RFC-0111 24-byte format; HIGH-1 NEW: DVEC 1-byte length clarified as probe-specific; HIGH-3 NEW: RFC-0111 cited as TRAP authority; MED-1 NEW: BigInt limb byte order corrected to little-endian; DCS_OVERFLOW error description fixed |
| 2.4     | 2026-03-20 | CRIT-2/3 FIX: TRAP mantissa corrected to negative i64::MIN; CRIT-6: Core Principle 5 DFP exception clarified; NEW-CRIT-1: Probe scope disclosure added; MED-7/8/9: Known Issues populated; MED-11: Scheduling note added; HIGH-5: Entry 15 RFC-0104 Normal class note added                                                    |
| 2.5     | 2026-03-20 | Added Entry 16 (Struct field ordering); Struct serialization format defined; MED-7: Struct field ordering now tested; MED-6: RFC-0105 Dqa::new() canonicalization clarified; RFC-0111 Optional duplicate removed; RFC-0104 Normal class comment fixed                                                                          |
| 2.5.1   | 2026-03-20 | Post-review prose fixes: TRAP box description corrected (upper vs lower 8 bytes); Struct deserialization schema-driven TRAP rules added; Entries 5/9 duplicate leaf hash noted in Known Issues                                                                                                                                 |
| 2.6.0   | 2026-12-11 | Added u16/u32/u64 fixed-width unsigned integer primitives to Part 3 (additive; no existing encoding changed) so RFC-0985's governance proposal preimage integer fields have a specified deterministic encoding; DCS_SHORT_READ error code added                                                                                |

### Known Issues

The following issues are acknowledged limitations and do not block conformance:

| ID     | Description                                                                                                                                                                                                                                                                                                     |
| ------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| CRIT-4 | DCS probe DQA elements (entries 0-3) use 16-byte native DqaEncoding per RFC-0105. RFC-0112's DVEC probe uses 24-byte promoted format for DQA elements. Implementations conformant to RFC-0112 will produce different leaf hashes for these entries.                                                             |
| MED-8  | DQA(0,0) and already-canonical DQA untested in probe                                                                                                                                                                                                                                                            |
| MED-9  | RFC-0113 Global TRAP Invariant (row-major TRAP ordering) not documented in RFC-0126                                                                                                                                                                                                                             |
| —      | Entries 5 (Option::None) and 9 (Bool false) produce identical leaf hashes (`6e340b9c…`) because both encode to single byte `0x00`. Domain-separated leaf hashing prevents Merkle root collision. Implementations that check "all leaf hashes must be unique" will incorrectly flag this — it is safe by design. |

## Version History

| Version | Date       | Author     | Changes                                                                                                                                                                                                                                                                                                                                                                                |
| ------- | ---------- | ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0     | 2026-03-16 | CipherOcto | Initial draft with duplicated definitions                                                                                                                                                                                                                                                                                                                                              |
| 1.1     | 2026-03-16 | CipherOcto | Removed duplication - references authoritative RFCs                                                                                                                                                                                                                                                                                                                                    |
| 1.2     | 2026-03-16 | CipherOcto | Added JSON Serialization (Part 2) for RFC-0903                                                                                                                                                                                                                                                                                                                                         |
| 2.0     | 2026-03-19 | CipherOcto | Added Part 3: Deterministic Canonical Serialization (DCS)                                                                                                                                                                                                                                                                                                                              |
| 2.1     | 2026-03-19 | CipherOcto | Adversarial review fixes: CRIT-1/2/3/4, HIGH-1/2/3/4/5, MED-1/2/3                                                                                                                                                                                                                                                                                                                      |
| 2.2     | 2026-03-20 | CipherOcto | CRIT-1/2/3/4: probe count 16, TRAP 24-byte, DQA i64, enum i128; HIGH-1/2/3/4/5: JSON whitespace, BIGINT TRAP 12-byte, Merkle domain sep, string 1MB, DFP exception; MED-1/5: known issues, Chinese char removed                                                                                                                                                                        |
| 2.3     | 2026-03-20 | CipherOcto | CRIT-1 NEW: RFC-0111 added as required dependency; CRIT-2 NEW: Numeric TRAP corrected to RFC-0111 24-byte format; HIGH-1 NEW: DVEC 1-byte length clarified as probe-specific; HIGH-3 NEW: RFC-0111 cited as TRAP authority; MED-1 NEW: BigInt limb byte order corrected to little-endian; DCS_OVERFLOW error description fixed                                                         |
| 2.4     | 2026-03-20 | CipherOcto | CRIT-2/3: TRAP mantissa negative; CRIT-6: DFP exception clarified; NEW-CRIT-1: probe scope; MED-7/8/9: known issues; MED-11: scheduling; HIGH-5: Entry 15 RFC-0104 note                                                                                                                                                                                                                |
| 2.5.1   | 2026-03-20 | CipherOcto | Post-review prose fixes: TRAP box description corrected (upper vs lower 8 bytes); Struct deserialization schema-driven TRAP rules added; Entries 5/9 duplicate leaf hash noted in Known Issues                                                                                                                                                                                         |
| 2.6.0   | 2026-12-11 | CipherOcto | Added fixed-width unsigned integer primitives u16/u32/u64 (big-endian, no length prefix, single canonical form, zero-is-a-value, short read TRAPs) so integer fields such as those in RFC-0985's governance proposal preimage have a specified deterministic encoding; the existing u32 encoding is restated, not changed; no signed primitives added; DCS_SHORT_READ error code added |

## Compatibility

### Binary Serialization

- Version byte (where present) allows format evolution
- Old versions TRAP on deserialization
- Forward compatibility not guaranteed

### JSON Serialization

- Implementations MUST produce canonical output
- Consumers MAY accept non-canonical but SHOULD reject
- Version negotiation not supported

### DCS Serialization

- All types have canonical form - no alternative representations allowed
- Invalid inputs TRAP before serialization (cannot produce non-canonical output)
- Merkle probe root provides cross-implementation verification

## Future Work

1. **DecimalEncoding**: RFC-0111 DECIMAL type serialization
2. **Enum/Union Tags**: Type-safe wrapper for multi-type numeric values
3. **Binary Object Signing (BOS)**: Canonical binary serialization wrapper
4. **Schema Validation**: JSON Schema for canonical JSON validation

## Related Use Cases

- UC-0903: Virtual API Key System (uses JSON serialization)
- UC-XXX: Cross-chain state verification (future)
- UC-XXX: Deterministic proof verification (future)

## References

- [RFC-0104: Deterministic Floating-Point](0104-deterministic-floating-point.md)
- [RFC-0105: Deterministic Quant Arithmetic](0105-deterministic-quant-arithmetic.md)
- [RFC-0110: Deterministic BIGINT](0110-deterministic-bigint.md)
- [RFC-0111: Deterministic DECIMAL](0111-deterministic-decimal.md)
- [RFC-0112: Deterministic Vectors](0112-deterministic-vectors.md)
- [RFC-0113: Deterministic Matrices](0113-deterministic-matrices.md)
- [RFC-0903: Virtual API Key System](../../final/economics/0903-virtual-api-key-system.md)
- [DCS Probe Script: compute_dcs_probe_root.py](../../../scripts/compute_dcs_probe_root.py)

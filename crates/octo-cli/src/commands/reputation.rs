//! `octo reputation show` — RFC-0011-b §Specification
//!
//! Thin Layer C wrapper over the `octo-reputation` substrate crate's
//! `projection` module (Layer B `[ADD]` per RFC-0011-b §7.4).
//! Operator invocation → clap parse → substrate `project()` +
//! `attestations()` calls → JSON envelope render. No business logic in
//! this module; all decisions live in `octo_reputation::projection`.
//!
//! ## Mode gating (RFC-0011-b §Roles and Authorities)
//!
//! All four modes (Human / Ci / Dev / Auditor) may invoke `show`. The
//! Auditor fail-closed-on-revoked behavior lives at the substrate
//! boundary (per §Security Considerations 3); the CLI propagates the
//! substrate `ReputationRevoked` to the `ReputationRevoked` exit-21
//! variant regardless of caller mode.
//!
//! ## `--no-anchor-verify` (DEV-ONLY escape hatch)
//!
//! Per RFC-0011-b §Security Considerations 1a, `--no-anchor-verify` is
//! REJECTED in Human / Ci / Auditor modes with exit 2. v1.0 does not
//! yet wire the substrate anchor verifier; the flag is parsed but the
//! substrate ignores it. The CLI still gates the flag at the
//! operator-mode boundary so future substrate wiring inherits the
//! mode-gating contract for free.

use clap::Subcommand;
use octo_reputation::{
    projection_attestations, projection_project, AnchorRef, AttestationSummary,
    ReputationComponents, Role,
};

use crate::error::{sanitize_substrate_error, OctoCliError};
use crate::flags::OperatorMode;
use crate::output::OutputEnvelope;
use crate::Octo;

/// CLI-facing reputation subcommand enum (Layer C; delegates to
/// `octo_reputation::projection` substrate for decisions).
/// `#[non_exhaustive]` per F-14 — future amendments add variants
/// (e.g., `List`, `History`) without central enum edits.
#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReputationAction {
    /// Show the reputation record for one `(did, role)` tuple.
    Show {
        /// Subject DID. When omitted, the active identity DID is used
        /// (Human / Ci / Dev modes only; Auditor requires `--did`).
        #[arg(long)]
        did: Option<String>,
        /// Role slug (e.g., `builder`, `provider`, `recorder`).
        #[arg(long)]
        role: String,
        /// Inclusive lower bound on `recorded_at_unix` for the
        /// attestation window (RFC-0011-b §7.6). Default: `0`.
        #[arg(long, default_value_t = 0_i64)]
        since: i64,
        /// Maximum number of attestations returned (RFC-0011-b §7.6).
        /// Hard cap: 1000. CLI rejects `--limit > 1000` with exit 2.
        #[arg(long, default_value_t = 10_u32, value_parser = limit_in_range)]
        limit: u32,
        /// Skip anchor-chain verification (DEV-ONLY escape hatch per
        /// RFC-0011-b §Security Considerations 1a). Rejected in
        /// Human / Ci / Auditor modes with exit 2.
        #[arg(long)]
        no_anchor_verify: bool,
        /// Optional anchor hex digest filter — restricts the
        /// attestation window to attestations anchored under the
        /// supplied BLAKE3-256 anchor (RFC-0955-r1 §Wire Contract).
        #[arg(long)]
        anchor: Option<String>,
    },
}

/// CLI-side output struct — RFC-0011-b §7.3 Output Envelope.
///
/// Built at the dispatch boundary by composing the substrate
/// `ReputationRecord` with the substrate `attestations()` window. Per
/// RFC-0011-b §7.3 this is a **wrapper** payload, NOT a 1:1 mirror
/// of `ReputationRecord` — the substrate owns the canonical aggregate
/// and the CLI composes the attestation window at the envelope
/// boundary. There is no `From<ReputationRecord>` impl; dispatch
/// constructs the value in one place so when substrate fields change
/// the conversion is re-audited at a single call site
/// (RFC-0011-b §7.3 re-export audit block).
#[derive(serde::Serialize, Debug, schemars::JsonSchema)]
pub struct ReputationShowOutput {
    /// Subject DID (canonical `did:octo:` wire form per the substrate
    /// `RecorderDid::to_wire()`; the CLI surfaces the substrate
    /// canonical form unchanged).
    pub did: String,
    /// Role slug (RFC-0011-b §7.4 `Role`).
    pub role: String,
    /// Composite score (substrate-owned RFC-0968 §9; surfaced via the
    /// canonical RFC-0104 Dfp wire form).
    #[schemars(with = "String")]
    pub score: octo_determin::Dfp,
    /// 4-Dfp breakdown per RFC-0011-b §7.5.
    #[schemars(with = "String")]
    pub components: ReputationComponents,
    /// Most-recent-first window of attestation summaries
    /// (RFC-0011-b §7.6). Substrate `attestations()` is the source of
    /// truth; the CLI never recomputes the window.
    #[schemars(with = "Vec<String>")]
    pub attestations: Vec<AttestationSummary>,
    /// RFC 3339 UTC mirror of the substrate aggregate read timestamp
    /// (RFC-0011-b §7.3 — `last_updated_unix` is the substrate field;
    /// `executed_at_unix` is the envelope-level timestamp at the
    /// envelope layer, RFC-0011-c §9.4).
    pub last_updated_unix: i64,
    /// Reference to the last anchor on chain (RFC-0955-r1 §Wire
    /// Contract). `None` if the subject has never been anchored.
    #[schemars(with = "Option<String>")]
    pub anchor_ref: Option<AnchorRef>,
}

/// Dispatch a parsed `octo reputation ...` invocation to its handler.
pub fn dispatch(action: &ReputationAction, cli: &Octo) -> Result<(), OctoCliError> {
    match action {
        ReputationAction::Show {
            did,
            role,
            since,
            limit,
            no_anchor_verify,
            anchor,
        } => show_reputation(
            did.clone(),
            role.clone(),
            *since,
            *limit,
            *no_anchor_verify,
            anchor.clone(),
            cli,
        ),
    }
}

/// clap value-parser enforcing the RFC-0011-b §7.6 hard cap of 1000
/// on `--limit`. Returns the validated value on success; clap turns
/// the `Err` into a `ClapParse` error (exit 2) so the operator sees
/// the standard `--limit` range error message.
fn limit_in_range(s: &str) -> Result<u32, String> {
    let n: u32 = s
        .parse()
        .map_err(|_| format!("--limit must be a non-negative integer (got `{s}`)"))?;
    if n == 0 {
        return Err("--limit must be at least 1 (use 1 to fetch a single attestation)".to_string());
    }
    if n > 1000 {
        return Err(format!(
            "--limit must not exceed 1000 per RFC-0011-b §7.6 (got `{n}`)"
        ));
    }
    Ok(n)
}

/// `octo reputation show [--did <did>] --role <role> [--since <unix>] [--limit <N>]`
///
/// Read-only projection of the substrate `ReputationRecord` plus the
/// attestation window for one `(did, role)` tuple. No confirmation
/// gate — `show` is read-only across all four operator modes per
/// RFC-0011-b §Roles and Authorities.
#[allow(clippy::too_many_arguments)]
fn show_reputation(
    did: Option<String>,
    role: String,
    since: i64,
    limit: u32,
    no_anchor_verify: bool,
    anchor: Option<String>,
    cli: &Octo,
) -> Result<(), OctoCliError> {
    let mode = cli.mode.mode;
    if no_anchor_verify && !matches!(mode, OperatorMode::Dev) {
        // RFC-0011-b §Security Considerations 1a: DEV-ONLY escape
        // hatch. The flag is rejected in Human / Ci / Auditor modes.
        return Err(OctoCliError::NoAnchorVerifyInMode {
            mode: mode_label(mode),
        });
    }

    // `--anchor <hex>` is parsed but the substrate anchor filter is
    // not yet wired in Phase 1. The CLI accepts the flag for
    // forward-compat; v1.0 ignores the filter and returns the full
    // window. The flag surface stays stable across substrate land.
    let _ = anchor;

    let role = Role::parse(&role).map_err(|e| OctoCliError::InvalidRoleSlug {
        slug: sanitize_substrate_error(&role),
        reason: e.to_string(),
    })?;

    // Resolve the subject DID. v1.0 expects the operator to pass
    // `--did` explicitly; `octo reputation show` without `--did`
    // resolves to `OctoCliError::NoActiveIdentity` (exit 2) when the
    // active-identity lookup path is not wired — `identity show`
    // remains the canonical substrate source for active DID
    // resolution per RFC-0011-b §7.2.
    let did_str = did.ok_or(OctoCliError::NoActiveIdentity)?;
    let subject = parse_did_bytes(&did_str)?;

    // Layer-B substrate call. Phase 1 returns the canonical
    // zero-record + empty window (RFC-0968 §10 baseline). The
    // substrate clock is `i64::MIN` as the "never updated"
    // sentinel; the CLI renders it through the same envelope
    // boundary as any other timestamp.
    let record = projection_project(&subject, &role, i64::MIN);
    let window = projection_attestations(&subject, &role, since, limit as usize);

    // Subject DID is rendered via the substrate canonical wire
    // form (`octo_reputation::RecorderDid::to_wire()`). The
    // substrate owns the wire encoding (RFC-0010 +
    // RFC-0968 §2 — the CLI never re-encodes the DID, it
    // surfaces the substrate's canonical form unchanged). When
    // the DID cannot be encoded (malformed discriminator), the
    // CLI falls back to the lower-case hex form of the raw
    // 52-byte payload — diagnostic-safe and still round-trippable.
    let did_wire = record
        .did
        .to_wire()
        .unwrap_or_else(|_| hex::encode(record.did.as_bytes()));
    let output = ReputationShowOutput {
        did: did_wire,
        role: record.role.to_string(),
        score: record.score,
        components: record.components,
        attestations: window,
        last_updated_unix: record.last_updated_unix,
        anchor_ref: record.anchor_ref,
    };

    render_envelope("octo.reputation.show.v1", output, cli)
}

/// Parse a canonical `did:octo:` DID string into the substrate
/// `RecorderDid` 52-byte array.
///
/// **The parser reads the form the substrate emits** — the RFC-0010
/// canonical wire form `did:octo:z<base58btc>` — through
/// [`octo_reputation::types::RecorderDid::from_wire`], which is the exact
/// inverse of the encoder the substrate uses.
///
/// The two **retired** hex spellings — `did:octo:<104 hex>` and
/// `did:octo:0x<104 hex>` — are **not** accepted. RFC-0873 elected the
/// canonical DID as the one identity form and retired the legacy hex
/// forms, so a command that took them as input named a form the substrate
/// does not emit. The old parser accepted the raw 104-char hex body and
/// refused the substrate's own wire form, so neither command could read
/// what the other one wrote.
///
/// Anything that is not the canonical wire form returns `IdentityNotFound`
/// (exit 4) per the substrate `[ADD]` error map in RFC-0011-b §Substrate
/// `[ADD]` Signatures — the operator-friendly fallback when the DID cannot
/// be resolved.
fn parse_did_bytes(s: &str) -> Result<octo_reputation::RecorderDid, OctoCliError> {
    octo_reputation::types::RecorderDid::from_wire(s).map_err(|_| {
        // The rejection **names the shape it rejected** — the canonical wire
        // form the substrate emits — so the operator is told what to type.
        OctoCliError::IdentityNotFound(format!(
            "the reputation identifier must be the canonical wire form did:octo:z<base58btc>; {} is not",
            sanitize_substrate_error(s)
        ))
    })
}

/// Render an output envelope for the given payload (serializable).
///
/// Mirrors the `role::render_envelope` helper — schema string is
/// the `OutputEnvelope::command` field per RFC-0011-c §9.4.
fn render_envelope<T: serde::Serialize>(
    schema: &'static str,
    data: T,
    cli: &Octo,
) -> Result<(), OctoCliError> {
    let env = OutputEnvelope::new(schema, data);
    env.render(cli.output.json, cli.output.no_color)
        .map_err(|e| {
            OctoCliError::Internal(sanitize_substrate_error(&format!("render envelope: {e}")))
        })
}

/// Map [`OperatorMode`] to a stable lowercase label used in
/// `OctoCliError::NoAnchorVerifyInMode`'s `mode` field.
fn mode_label(m: OperatorMode) -> &'static str {
    match m {
        OperatorMode::Human => "human",
        OperatorMode::Ci => "ci",
        OperatorMode::Auditor => "auditor",
        OperatorMode::Dev => "dev",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parser reads the form the substrate emits: the canonical wire
    /// form `did:octo:z<base58btc>`. A DID that went out through the
    /// substrate's own encoder comes back as the same 52 bytes.
    #[test]
    fn parse_did_accepts_the_canonical_wire_form() {
        // The 32-byte hash prefix carries the identity; the 20-byte
        // version discriminator is the zero tail every construction in the
        // tree uses, and the wire form does not carry it.
        let mut bytes = [0u8; 52];
        for (i, b) in bytes.iter_mut().take(32).enumerate() {
            *b = (i as u8).wrapping_mul(7);
        }
        let recorder = octo_reputation::types::RecorderDid::from_array(bytes);
        assert!(recorder.has_zero_discriminator());
        let wire = recorder.to_wire().expect("the substrate encodes it");
        let parsed = parse_did_bytes(&wire).expect("the canonical wire form must parse");
        assert_eq!(parsed.as_bytes(), recorder.as_bytes());
    }

    /// The wire form carries the 32-byte hash prefix only, so a DID whose
    /// 20-byte discriminator is not the zero tail does not survive the
    /// wire. The substrate's own constructions all use the zero tail, and
    /// `has_zero_discriminator` is how a caller checks that.
    #[test]
    fn a_did_with_a_non_zero_discriminator_does_not_survive_the_wire() {
        let mut bytes = [0u8; 52];
        bytes[32] = 1;
        let recorder = octo_reputation::types::RecorderDid::from_array(bytes);
        assert!(!recorder.has_zero_discriminator());
        let wire = recorder.to_wire().expect("the substrate encodes it");
        let parsed = parse_did_bytes(&wire).expect("the canonical wire form must parse");
        assert_ne!(
            parsed.as_bytes(),
            recorder.as_bytes(),
            "the discriminator does not travel, so the 52 bytes differ"
        );
    }

    /// RFC-0873 retired the legacy hex forms, so the parser refuses them:
    /// a `did:octo:<104 hex>` body is not a form the substrate emits.
    #[test]
    fn parse_did_rejects_the_retired_unmarked_hex_spelling() {
        let did = format!("did:octo:{}", "a".repeat(104));
        let err = parse_did_bytes(&did).unwrap_err();
        // Wraps the `IdentityNotFound` variant; exact message is sanitized.
        assert!(matches!(err, OctoCliError::IdentityNotFound(_)));
    }

    /// The marked hex spelling is retired too.
    #[test]
    fn parse_did_rejects_the_retired_marked_hex_spelling() {
        let did = format!("did:octo:0x{}", "a".repeat(104));
        let err = parse_did_bytes(&did).unwrap_err();
        assert!(matches!(err, OctoCliError::IdentityNotFound(_)));
    }

    #[test]
    fn parse_did_rejects_missing_prefix() {
        let s = "0".repeat(104);
        let err = parse_did_bytes(&s).unwrap_err();
        // Wraps the `IdentityNotFound` variant; exact message is sanitized.
        assert!(matches!(err, OctoCliError::IdentityNotFound(_)));
    }

    #[test]
    fn parse_did_rejects_short_hex() {
        let s = format!("did:octo:{}", "a".repeat(100));
        let err = parse_did_bytes(&s).unwrap_err();
        assert!(matches!(err, OctoCliError::IdentityNotFound(_)));
    }
}

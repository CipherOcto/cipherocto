//! `octo-wallet` CLI binary.
//!
//! Subcommands per S01 plan §3 Step 6 + mission `0102-a-wallet-foundation` §Acceptance:
//! - `init --node-type <wholesale|self-host|hybrid>` — bootstrap identity
//! - `import --from starkli --path <keystore.json>` — (S01 Step 2; Starkli import)
//! - `export --to starkli --out <keystore.json>` — (S01 Step 2; Starkli export)
//! - `derive-cap --audience <DID> --channel <id>` — derive capability key
//! - `vault put --slot <id>` — store provider key (passphrase prompted)
//! - `vault get --slot <id>` — retrieve provider key (passphrase prompted)
//! - `vault list` — list slot IDs
//!
//! Passphrase is ALWAYS prompted via stdin (`rpassword`) — NEVER argv (visible in `ps`).

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use std::io::{Read as _, Write as _};

use octo_wallet::keystore::StarkliCompat;
use octo_wallet::{vault::Vault, AudienceId, CapabilityKey, ChannelId, IdentityKey, NodeType};
use quota_router_storage::ask::{
    AskError, AskSigned, AskSignedError, AskUnsignedPayload, ModelRateTable, ModelRef,
    NodeType as StorageNodeType,
};

#[derive(Debug, Parser)]
#[command(name = "octo-wallet", version, about = "CipherOcto wallet CLI")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Initialize a new identity (writes 32-byte seed to `--seed-out`).
    Init {
        #[arg(long, value_enum)]
        node_type: CliNodeType,
        #[arg(long, default_value = "identity.seed")]
        seed_out: PathBuf,
    },

    /// Import an identity key from an external keystore format.
    Import {
        #[arg(long, value_enum, default_value_t = KeystoreFormat::Starkli)]
        from: KeystoreFormat,
        #[arg(long)]
        path: PathBuf,
        #[arg(long, default_value = "identity.seed")]
        seed_out: PathBuf,
        /// Read the passphrase from stdin instead of prompting on the TTY.
        #[arg(long, default_value_t = false)]
        passphrase_stdin: bool,
    },

    /// Export an identity key to an external keystore format.
    Export {
        #[arg(long, value_enum, default_value_t = KeystoreFormat::Starkli)]
        to: KeystoreFormat,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "identity.seed")]
        seed: PathBuf,
        /// Read the passphrase from stdin instead of prompting on the TTY.
        #[arg(long, default_value_t = false)]
        passphrase_stdin: bool,
    },

    /// Derive a capability key for (audience, channel).
    DeriveCap {
        #[arg(long)]
        audience: String,
        #[arg(long)]
        channel: String,
        #[arg(long)]
        seed: PathBuf,
        /// Hex output (default); `--no-hex` prints raw bytes to stdout (UNSAFE for shell pipes).
        #[arg(long, default_value_t = true)]
        hex: bool,
    },

    /// Vault operations.
    Vault {
        #[command(subcommand)]
        op: VaultOp,
    },

    /// Ask marketplace operations (RFC-0959 §Roles).
    ///
    /// Note on the RFC reference: this and the other CLI surfaces in
    /// these crates were previously cited as "RFC-0959 §CLI". RFC-0959
    /// has no such section. Its only normative statement of the CLI
    /// surface is the `CLI Operator` row in the §Roles and Authorities
    /// coverage table, which is where these citations now point. See
    /// mission `rfc-citations-in-rust-source-name-sections-that-do-not-exist`.
    Ask {
        #[command(subcommand)]
        op: AskOp,
    },
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
enum KeystoreFormat {
    Starkli,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
enum CliNodeType {
    Wholesale,
    SelfHost,
    Hybrid,
}

impl From<CliNodeType> for NodeType {
    fn from(c: CliNodeType) -> Self {
        match c {
            CliNodeType::Wholesale => Self::Wholesale,
            CliNodeType::SelfHost => Self::SelfHost,
            CliNodeType::Hybrid => Self::Hybrid,
        }
    }
}

impl From<CliNodeType> for StorageNodeType {
    fn from(c: CliNodeType) -> Self {
        match c {
            CliNodeType::Wholesale => Self::Wholesale,
            CliNodeType::SelfHost => Self::SelfHost,
            CliNodeType::Hybrid => Self::Hybrid,
        }
    }
}

#[derive(Debug, Subcommand)]
enum VaultOp {
    /// Encrypt a key into the named vault slot. Passphrase prompted.
    Put {
        #[arg(long)]
        slot: String,
        /// Read plaintext from stdin instead of prompting.
        #[arg(long, default_value_t = false)]
        stdin: bool,
    },
    /// Decrypt + print a vault slot's key. Passphrase prompted.
    Get {
        #[arg(long)]
        slot: String,
    },
    /// List all vault slot IDs.
    List,
}

/// Ask marketplace subcommands (RFC-0959 §Roles).
///
/// `publish` builds a signed `AskSigned` from CLI args + the wallet seed
/// and emits the JSON envelope to stdout. The signer is the Ed25519 key
/// derived from `--seed` (same as `init`).
#[derive(Debug, Subcommand)]
enum AskOp {
    /// Publish a signed Ask (RFC-0959 §Roles; mission 0959-a AC).
    ///
    /// Reads the wallet seed from `--seed`, builds an `AskUnsignedPayload`
    /// from the CLI args, signs via `AskSigned::sign`, and emits the
    /// JSON envelope to stdout. The asker DID is derived from the seed
    /// (Ed25519 verifying key → `did:octo:b<base58btc>` form per RFC-0009).
    Publish {
        /// `NodeType` of the asker (`wholesale` / `self-host` / `hybrid`).
        #[arg(long, value_enum)]
        node_type: CliNodeType,
        /// Model reference `namespace/family` (e.g., `openai/gpt-4`).
        #[arg(long)]
        model: String,
        /// Per-axis rate entries as `axis_id:rate_per_1k` pairs, comma-separated.
        /// Example: `--axes input_tokens_per_1k:30,output_tokens_per_1k:60`
        ///
        /// **The axis id is taken verbatim and is not validated against a
        /// registry.** A misspelling is accepted silently and is not an
        /// error: settlement looks the id up in the Ask's own rate table,
        /// fails to find it, and falls back to the axis's default rate.
        /// Measured: publishing `input_tokens_per_1K:90000` (capital K)
        /// settles at `30_000` — the default — not the `90_000` intended.
        ///
        /// So a typo charges the *seller* less than they meant to charge,
        /// with no error at publish time. `PricingAxisRegistry` and the
        /// `axis_registry_toml` loader exist to validate these ids but are
        /// not consulted here, because a deployment may legitimately
        /// define custom axes via `pricing-axes.toml` / `with_axes`. See
        /// deferred mission
        /// `ask-axis-ids-are-never-validated-against-the-axis-registry`.
        #[arg(long, value_delimiter = ',')]
        axes: Vec<String>,
        /// TTL in Unix seconds (Ask is invalid after this).
        #[arg(long)]
        ttl_unix: u64,
        /// Jurisdiction tag(s) (at least one required by RFC-0959).
        #[arg(long, value_delimiter = ',')]
        jurisdiction: Vec<String>,
        /// 32-hex-character nonce (16 bytes). Defaults to BLAKE3("ask-nonce:v1")
        /// for deterministic test fixtures; pass explicit hex for production.
        ///
        /// **The shipped default does not satisfy this contract.** The literal
        /// below is 64 hex chars (32 bytes); validation requires 32 hex chars
        /// (16 bytes). Running `ask publish` without `--nonce-hex` therefore
        /// fails: `nonce must be 16 bytes (32 hex chars), got 32`. Measured on
        /// the built binary. Every test in `ask_publish_cli.rs` passes
        /// `--nonce-hex` explicitly, so the default is never exercised.
        ///
        /// Also unbounded: `--axes <id>:<rate>` accepts up to `i64::MAX`, and
        /// such a rate publishes and signs successfully. See mission
        /// `ask-publish-fails-with-its-own-default-nonce`.
        #[arg(
            long,
            default_value = "8c3e6f4b2a1d9e7c5f8b3a6d9c2e5f8b1a4d7c0e3f6b9a2d5c8e1f4b7a0d3c6f"
        )]
        nonce_hex: String,
        /// Unix timestamp at which the payload is assembled. Defaults to
        /// wall-clock `now` (Unix seconds).
        #[arg(long, default_value_t = 0)]
        published_at_unix: u64,
        /// Path to the 32-byte wallet seed (written by `init`).
        #[arg(long, default_value = "identity.seed")]
        seed: PathBuf,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Read a passphrase without ever taking it from argv. `from_stdin` is
/// the non-interactive path used by tests and scripts; otherwise the
/// prompt goes through `rpassword` (no echo).
fn read_passphrase(prompt: &str, from_stdin: bool) -> Result<String, Box<dyn std::error::Error>> {
    if from_stdin {
        let mut line = String::new();
        std::io::BufRead::read_line(&mut std::io::stdin().lock(), &mut line)?;
        Ok(line.trim_end_matches(['\r', '\n']).to_owned())
    } else {
        Ok(rpassword::prompt_password(prompt)?)
    }
}

fn cmd_init(
    node_type: CliNodeType,
    seed_out: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let id = IdentityKey::generate()?;
    // The raw master seed, written through the substrate's permission
    // primitive so it is 0o600 from birth. `std::fs::write` would create
    // it at `0o666 & !umask` (0o664 here) and leave it readable to every
    // local user until the chmod below - and readable for good if the
    // process dies in between. This is the only writer in the crate that
    // emits the RAW seed rather than ciphertext, and it was the one
    // writer the primitive never reached.
    {
        use std::io::Write as _;
        let mut f = octo_wallet::fs_perms::create_private(seed_out)?;
        f.write_all(&id.seed_bytes_for_hkdf()?)?;
        f.sync_all()?;
    }
    let nt: NodeType = node_type.into();
    eprintln!(
        "initialized identity (node-type={nt}) seed={} public_key={}",
        seed_out.display(),
        hex::encode(id.public_key_bytes()),
    );
    Ok(())
}

fn cmd_vault(op: VaultOp) -> Result<(), Box<dyn std::error::Error>> {
    let vault = Vault::open_default()?;
    match op {
        VaultOp::Put { slot, stdin } => {
            let passphrase = rpassword::prompt_password("vault passphrase: ")?;
            let plaintext = if stdin {
                let mut buf = Vec::new();
                std::io::stdin().read_to_end(&mut buf)?;
                buf
            } else {
                rpassword::prompt_password("provider key (input hidden): ")?.into_bytes()
            };
            vault.put(&slot, &plaintext, &passphrase)?;
            eprintln!("stored slot `{slot}`");
            Ok(())
        }
        VaultOp::Get { slot } => {
            let passphrase = rpassword::prompt_password("vault passphrase: ")?;
            let mut buf = Vec::new();
            let handle = vault.get(&slot, &passphrase, &mut buf)?;
            std::io::stdout().write_all(handle.as_bytes())?;
            std::io::stdout().flush()?;
            Ok(())
        }
        VaultOp::List => {
            for s in vault.list()? {
                println!("{s}");
            }
            Ok(())
        }
    }
}

fn cmd_import(
    from: KeystoreFormat,
    path: &std::path::Path,
    seed_out: &std::path::Path,
    passphrase_stdin: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    match from {
        KeystoreFormat::Starkli => {}
    }
    let passphrase = read_passphrase("keystore passphrase: ", passphrase_stdin)?;
    let key = StarkliCompat.import(path, &passphrase)?;
    {
        use std::io::Write as _;
        let mut f = octo_wallet::fs_perms::create_private(seed_out)?;
        f.write_all(&key.seed_bytes_for_hkdf()?)?;
        f.sync_all()?;
    }
    eprintln!(
        "imported identity seed={} public_key={}",
        seed_out.display(),
        hex::encode(key.public_key_bytes()),
    );
    Ok(())
}

fn cmd_export(
    to: KeystoreFormat,
    out: &std::path::Path,
    seed: &std::path::Path,
    passphrase_stdin: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    match to {
        KeystoreFormat::Starkli => {}
    }
    let passphrase = read_passphrase("keystore passphrase: ", passphrase_stdin)?;
    let seed_bytes = std::fs::read(seed)?;
    if seed_bytes.len() != 32 {
        return Err(format!("seed must be 32 bytes, got {}", seed_bytes.len()).into());
    }
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&seed_bytes);
    let key = IdentityKey::from_seed(arr);
    StarkliCompat.export(&key, out, &passphrase)?;
    eprintln!("exported keystore {}", out.display());
    Ok(())
}

fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    match cli.cmd {
        Cmd::Init {
            node_type,
            seed_out,
        } => cmd_init(node_type, &seed_out),

        Cmd::Import {
            from,
            path,
            seed_out,
            passphrase_stdin,
        } => cmd_import(from, &path, &seed_out, passphrase_stdin),

        Cmd::Export {
            to,
            out,
            seed,
            passphrase_stdin,
        } => cmd_export(to, &out, &seed, passphrase_stdin),

        Cmd::DeriveCap {
            audience,
            channel,
            seed,
            hex,
        } => {
            let audience: AudienceId = audience.parse()?;
            let channel: ChannelId = channel.parse()?;
            let seed_bytes = std::fs::read(&seed)?;
            if seed_bytes.len() != 32 {
                return Err(format!("seed must be 32 bytes, got {}", seed_bytes.len()).into());
            }
            let mut arr = [0u8; 32];
            arr.copy_from_slice(&seed_bytes);
            let id = IdentityKey::from_seed(arr);
            let cap: CapabilityKey = octo_wallet::derive_capability_key(&id, &audience, &channel)?;
            if hex {
                println!("{}", hex::encode(cap.as_bytes()));
            } else {
                std::io::stdout().write_all(cap.as_bytes())?;
            }
            Ok(())
        }

        Cmd::Vault { op } => cmd_vault(op),

        Cmd::Ask { op } => match op {
            AskOp::Publish {
                node_type,
                model,
                axes,
                ttl_unix,
                jurisdiction,
                nonce_hex,
                published_at_unix,
                seed,
            } => ask_publish(
                node_type,
                &model,
                &axes,
                ttl_unix,
                &jurisdiction,
                &nonce_hex,
                published_at_unix,
                &seed,
            ),
        },
    }
}

/// Build + sign an Ask, emit JSON to stdout (RFC-0959 §Roles).
#[allow(clippy::too_many_arguments)]
fn ask_publish(
    node_type: CliNodeType,
    model: &str,
    axes: &[String],
    ttl_unix: u64,
    jurisdiction: &[String],
    nonce_hex: &str,
    published_at_unix: u64,
    seed: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::time::{SystemTime, UNIX_EPOCH};

    // 1. Parse node_type + model.
    let nt: StorageNodeType = node_type.into();
    let model_ref = ModelRef::parse(model).map_err(|e| format!("invalid --model: {e}"))?;

    // 2. Parse axes (axis_id:rate_per_1k pairs).
    let mut rates = Vec::with_capacity(axes.len());
    for entry in axes {
        let (axis_id, rate_str) = entry
            .split_once(':')
            .ok_or_else(|| format!("invalid --axes entry `{entry}` (expected `<axis>:<rate>`)"))?;
        let rate: u128 = rate_str
            .parse()
            .map_err(|e| format!("invalid rate for axis `{axis_id}`: {e}"))?;
        rates.push(quota_router_storage::ask::AxisRate {
            axis: axis_id.to_owned(),
            rate_per_1k: {
                let v: i64 = rate
                    .try_into()
                    .map_err(|_| format!("rate `{rate}` out of i64 range"))?;
                octo_determin::Dqa::new(v, 0)
                    .map_err(|e| format!("invalid rate `{rate}`: {e:?}"))?
            },
        });
    }
    let rate_table = ModelRateTable {
        model: model_ref.clone(),
        rates,
    };

    // 3. Parse nonce (16 bytes hex).
    let nonce_bytes = hex::decode(nonce_hex).map_err(|e| format!("invalid --nonce-hex: {e}"))?;
    if nonce_bytes.len() != 16 {
        return Err(format!(
            "nonce must be 16 bytes (32 hex chars), got {}",
            nonce_bytes.len()
        )
        .into());
    }
    let mut nonce = [0u8; 16];
    nonce.copy_from_slice(&nonce_bytes);

    // 4. Default published_at_unix to wall-clock now if not supplied.
    let published_at_unix = if published_at_unix == 0 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    } else {
        published_at_unix
    };

    // 5. Read 32-byte seed.
    let seed_bytes = std::fs::read(seed)?;
    if seed_bytes.len() != 32 {
        return Err(format!("seed must be 32 bytes, got {}", seed_bytes.len()).into());
    }
    let mut seed_arr = [0u8; 32];
    seed_arr.copy_from_slice(&seed_bytes);

    // 6. Build unsigned payload.
    let asker_did = derive_asker_did(&seed_arr);
    let payload = AskUnsignedPayload::new(
        asker_did,
        nt,
        model_ref.clone(),
        rate_table,
        ttl_unix,
        jurisdiction.to_vec(),
        published_at_unix,
        nonce,
    )
    .map_err(|e| match e {
        AskError::EmptyAskerDid => "asker DID is empty",
        AskError::EmptyModel => "model is empty",
        AskError::EmptyJurisdiction => "jurisdiction list is empty (at least one required)",
        AskError::EmptyNonce => "nonce is all-zero (use a real CSPRNG-generated nonce)",
        AskError::EmptyIdentitySeed => "identity seed is all-zero",
    })?;

    // 7. Sign.
    let signed = AskSigned::sign(payload, &seed_arr).map_err(|e| match e {
        AskSignedError::EmptyIdentitySeed => "identity seed is all-zero".to_owned(),
        AskSignedError::CanonicalSer(s) => format!("canonical_ser(payload) failed: {s}"),
        _ => "AskSigned::sign failed".to_owned(),
    })?;

    // 8. Emit JSON envelope.
    let out = serde_json::to_string(&signed).map_err(|e| format!("serialize AskSigned: {e}"))?;
    println!("{out}");
    Ok(())
}

/// Derive asker DID from the 32-byte Ed25519 seed (RFC-0009 §Identity Key Format).
///
/// Canonical form: `did:octo:b<hex-encoded 32-byte public-key>`. The proper
/// W3C `z<base58btc>` form requires the multibase + multihash codec wrappers
/// (RFC-0010 `unprefixed-bytes`); the hex form is the dev-friendly fallback
/// accepted by `quota-router-core::marketplace::reputation_compat::parse_canonical_did`.
/// Derive the asker DID as `did:octo:b<hex of the raw Ed25519 public key>`.
///
/// **This form is rejected by the canonical identity substrate.**
/// `octo_ident::CanonicalCodec::parse` accepts exactly two encodings — the
/// canonical `did:octo:z` + 43-44 char base58btc payload (RFC-0009
/// §Identity Key Format) and the legacy `did:octo:b` + 62-char / 52-char
/// base32 payload (RFC-0968 §6). The value produced here is 74 characters of
/// hex and matches neither, even with the legacy-bare flag enabled:
///
/// ```text
/// parse(wallet_did) = Err(InvalidLength(
///     "did:octo:b legacy form requires 52-char base32 payload"))
/// ```
///
/// Because it starts with the same `did:octo:b` prefix as the valid legacy
/// form, the diagnostic blames the base32 payload rather than the prefix —
/// it reads as a malformed legacy DID, not an unsupported one.
///
/// Every Ask this CLI publishes therefore carries an `asker_did` that is not a
/// valid identity in the system, in the field whose own doc cites
/// RFC-0009 §Identity Key Format. Recorded as deferred mission
/// `a-signed-ask-does-not-prove-who-published-it`; fixing it means choosing
/// the authoritative derivation, which RFC-0009 and RFC-0968 disagree on.
fn derive_asker_did(seed_arr: &[u8; 32]) -> String {
    let id = IdentityKey::from_seed(*seed_arr);
    let pk_bytes = id.public_key_bytes();
    let pk_hex = hex::encode(pk_bytes);
    format!("did:octo:b{pk_hex}")
}

//! Integration tests for the peer-table persistence layer.
//!
//! Uses `tempfile::tempdir()` for an isolated `$OCTO_HOME` substitute
//! so tests never touch the operator's real `$OCTO_HOME/mesh/peers.toml`.

use octo_ident::{CanonicalCodec, DidCodec};
use octo_mesh::{
    add_peer, list_peers, peer_table_path, remove_peer, EndpointUri, PeerFilter, TrustLevel,
};

fn canonical_did(seed_byte: u8) -> String {
    canonical_did_of_key(&[seed_byte; 32])
}

fn canonical_did_of_key(key: &[u8; 32]) -> String {
    let raw = CanonicalCodec::mint(key);
    let wire = CanonicalCodec::raw_to_wire(&raw).unwrap();
    wire.as_str().to_string()
}

#[test]
fn add_then_list_returns_record() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let uri = EndpointUri::parse("tcp://1.2.3.4:9000").unwrap();
    let did = canonical_did(1);

    add_peer(&did, &uri, home, 1_000_000).unwrap();

    let peers = list_peers(&PeerFilter::default(), home).unwrap();
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].peer_did, did);
    assert_eq!(peers[0].endpoint, uri);
    assert_eq!(peers[0].trust_level, TrustLevel::untrusted());
    assert_eq!(peers[0].last_seen_unix, 1_000_000);
}

#[test]
fn add_is_idempotent_upsert() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let uri1 = EndpointUri::parse("tcp://1.2.3.4:9000").unwrap();
    let uri2 = EndpointUri::parse("tcp://5.6.7.8:9001").unwrap();
    let did = canonical_did(2);

    add_peer(&did, &uri1, home, 1).unwrap();
    add_peer(&did, &uri2, home, 2).unwrap();

    let peers = list_peers(&PeerFilter::default(), home).unwrap();
    assert_eq!(
        peers.len(),
        1,
        "duplicate add must upsert (last-writer-wins)"
    );
    assert_eq!(peers[0].endpoint, uri2);
}

#[test]
fn remove_then_list_omits_peer() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let uri = EndpointUri::parse("tcp://1.2.3.4:9000").unwrap();
    let did = canonical_did(3);

    add_peer(&did, &uri, home, 1).unwrap();
    remove_peer(&did, home, 2).unwrap();

    let peers = list_peers(&PeerFilter::default(), home).unwrap();
    assert_eq!(peers.len(), 0);
}

#[test]
fn remove_absent_peer_is_idempotent() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let did = canonical_did(4);

    // Should not error on missing peer (RFC-0011-f §Subcommand Taxonomy
    // `peer remove` — idempotent).
    remove_peer(&did, home, 1).unwrap();
    remove_peer(&did, home, 2).unwrap();
}

#[test]
fn list_empty_when_no_table_exists() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();

    let peers = list_peers(&PeerFilter::default(), home).unwrap();
    assert_eq!(peers.len(), 0);
}

#[test]
fn add_rejects_invalid_endpoint_scheme() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let _did = canonical_did(5);

    // EndpointUri::parse gates the scheme, so the call site builds via
    // `EndpointUri::parse` and only passes valid URIs. The substrate
    // also rejects via the allowlist inside `add_peer`'s call site.
    let bad = EndpointUri::parse("file:///etc/passwd");
    assert!(bad.is_err());
    // Did NOT call add_peer — list remains empty.
    let peers = list_peers(&PeerFilter::default(), home).unwrap();
    assert_eq!(peers.len(), 0);
}

#[test]
fn add_rejects_invalid_did_shape() {
    use octo_mesh::MeshError;

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let uri = EndpointUri::parse("tcp://1.2.3.4:9000").unwrap();
    let bad_did = "did:octo:bnotbase32atall";

    let err = add_peer(bad_did, &uri, home, 1).expect_err("invalid DID must fail");
    assert!(matches!(err, MeshError::InvalidDidShape(_)));
}

#[test]
fn peer_table_path_resolves_under_mesh_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let path = peer_table_path(tmp.path());
    assert_eq!(path, tmp.path().join("mesh").join("peers.toml"));
}

/// RFC-0873 Rule F11: the peer table's key is a DID, so a record filed
/// under a legacy spelling is **re-keyed** to the canonical form rather
/// than duplicated — and two spellings of one peer are one record.
#[test]
#[allow(deprecated)] // the retired producer is called on purpose: the vector is about it
fn a_legacy_spelling_is_rekeyed_to_the_canonical_form() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let uri = EndpointUri::parse("tcp://1.2.3.4:9000").unwrap();

    // The same key, in the retired legacy hex spelling and in the
    // canonical one.
    // The retired **unmarked hex** spelling: the hex of the key, with
    // no `0x` marker. The producer helper for that spelling is
    // deprecated (RFC-0873 retired it), so the fixture spells the value
    // out — which is what an old artifact holds anyway.
    let key = [0x21u8; 32];
    let legacy = format!(
        "did:octo:{}",
        key.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );
    let canonical = canonical_did(0x21);

    // The operator's table holds the legacy spelling — a table written
    // before the form change.
    let path = peer_table_path(home);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        format!(
            "schema_version = 1\n\n[[peers]]\npeer_did = \"{legacy}\"\nendpoint = \"tcp://1.2.3.4:9000\"\ntrust_level = \"untrusted\"\nlast_seen_unix = 1\ncapabilities = []\n"
        ),
    )
    .unwrap();

    // The load re-keys it.
    let peers = list_peers(&PeerFilter::default(), home).unwrap();
    assert_eq!(peers.len(), 1);
    assert_eq!(
        peers[0].peer_did, canonical,
        "the record is re-keyed to the canonical form"
    );

    // And adding the canonical spelling is the **same** peer, not a
    // second one.
    add_peer(&canonical, &uri, home, 2).unwrap();
    let peers = list_peers(&PeerFilter::default(), home).unwrap();
    assert_eq!(
        peers.len(),
        1,
        "two spellings of one peer are one record"
    );
}

/// RFC-0873 Rule F8: the retired base32 spelling is refused at the
/// boundary — the peer table's key is a DID, and a retired spelling is
/// not one.
#[test]
fn the_retired_base32_spelling_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let uri = EndpointUri::parse("tcp://1.2.3.4:9000").unwrap();
    // A base32 payload of 52 characters whose last character is `a` —
    // the shape RFC-0874 §A2 pins.
    let retired = format!("did:octo:b{}", "a".repeat(52));
    let err = add_peer(&retired, &uri, home, 1).expect_err("the retired spelling is refused");
    assert!(
        format!("{err:?}").contains("InvalidDidShape"),
        "the refusal names the shape: {err:?}"
    );
}

/// A canonical DID whose payload is **42** characters is accepted.
///
/// The codec's canonical branch requires a 43 to 44 character payload,
/// but a 32-byte base58btc payload is 42 to 44 characters — 42 when the
/// value's leading byte is zero. The peer table's add path validates
/// with the substrate's **vocabulary**, which accepts the whole range,
/// so an operator whose canonical DID falls in that subset is not told
/// their DID is an invalid shape.
///
/// The fixture is a **canonical** DID, not the signature form: the two
/// are byte-indistinguishable (RFC-0874 TV-0874-11), so only the
/// derivation says which one the vector is about. This key's canonical
/// payload is 42 characters; its signature-form payload is not, which is
/// exactly the point — the vector is about the canonical form.
#[test]
fn a_canonical_did_with_a_42_character_payload_is_accepted() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let uri = EndpointUri::parse("tcp://1.2.3.4:9000").unwrap();

    // A fixed key whose CANONICAL DID has a 42-character payload.
    let key: [u8; 32] = {
        let mut k = [0u8; 32];
        k[0] = 140;
        k[1] = 191;
        k[2] = 9;
        k
    };
    let did = octo_ident::did_forms::canonical_did_from_key(&key)
        .as_str()
        .to_owned();
    assert_eq!(
        did.len(),
        "did:octo:z".len() + 42,
        "the fixture's canonical DID must have a 42-character payload"
    );
    assert_ne!(
        octo_ident::did_forms::signature_did_from_key(&key).as_str(),
        did,
        "the fixture is the canonical form, not the signature form"
    );

    // The codec would refuse it — that is the point.
    assert!(
        CanonicalCodec::parse(&did, false).is_err(),
        "the fixture must be one the codec refuses, or the test proves nothing"
    );

    add_peer(&did, &uri, home, 1).expect("a canonical DID is accepted whatever its payload length");

    let peers = list_peers(&PeerFilter::default(), home).unwrap();
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].peer_did, did);
}

/// The **add** path refuses the retired hex spelling.
///
/// The load path accepts a retired spelling and re-keys it (a table
/// written before the form change must still open). The add path is an
/// operator typing a DID into a command, and the RFC's accepted-forms
/// column for this artifact does not include the retired form — so the
/// operator is told so rather than having it silently rewritten.
#[test]
fn the_add_path_refuses_the_retired_hex_spelling() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let uri = EndpointUri::parse("tcp://1.2.3.4:9000").unwrap();

    // The retired **unmarked hex** spelling: the hex of the key, with
    // no `0x` marker. The producer helper for that spelling is
    // deprecated (RFC-0873 retired it), so the fixture spells the value
    // out — which is what an old artifact holds anyway.
    let key = [0x21u8; 32];
    let legacy = format!(
        "did:octo:{}",
        key.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );

    let err = add_peer(&legacy, &uri, home, 1)
        .expect_err("the retired spelling is refused at the add path");
    assert!(
        format!("{err:?}").contains("InvalidDidShape"),
        "the refusal names the shape: {err:?}"
    );

    // And nothing was written.
    let peers = list_peers(&PeerFilter::default(), home).unwrap();
    assert!(
        peers.is_empty(),
        "a refused add must not leave a peer behind: {peers:?}"
    );
}

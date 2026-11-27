# Adversarial review: the RFC-0872 → RFC-0876 family (round 1)

**Review date:** 2026-11-27
**Branch:** `next`
**Status:** **CLOSED** — every round-1 finding is closed. The follow-on work
is recorded in §5 and §6; the items that are still open are named in §7.

**Oracles.** RFC-0872 (specialized node identity and the response envelope),
RFC-0873 (DID string forms and the migration), RFC-0874 (the amended DID
vocabulary), RFC-0875 (the node envelope path runs the dispatcher check set),
RFC-0876 (a request names its recipient by its canonical DID). The published
text of an RFC is the oracle; the code is the evidence. Where the two
disagree, the code is wrong.

**Scope.** This review is scoped to **this repository** — the CipherOcto
substrate on branch `next`. It reads and changes nothing outside it. The
wallet (`octo-wallet-ui`) is a separate project: this review states what the
wallet needs from this substrate, and stops there.

**Method.** Three independent read-only lenses reviewed the family against its
own text, with no shared context between them:

| lens                              | files it read                                                                                                                                 | report                                                   |
| --------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------- |
| the admission path                | `crates/octo-protocol/src/{dispatch,error,envelope,authorization}.rs`, the four node crates                                                   | `docs/review/2026-11-27-rfc-0872-family-r1-admission.md` |
| the identity forms                | `crates/octo-ident/src/{did_forms,lib,registry}.rs`, `crates/octo-ident-storage/src/did_registry.rs`, the governance vote path, the role path | `docs/review/2026-11-27-rfc-0872-family-r1-identity.md`  |
| the node wiring and the recipient | the four node crates, `crates/quota-router-core/src/node/mod.rs`, `octo-transport/src/{node_transport,request_response}.rs`                   | `docs/review/2026-11-27-rfc-0872-family-r1-wiring.md`    |

The three lenses returned **27 findings**: 2 HIGH, 10 MEDIUM, 15 LOW. Every
one was checked against the RFC before a fix was written; a finding that did
not survive that check was dropped rather than fixed.

---

## 1. What the family was reviewed for

The family is one change: a node envelope is admitted by a check set, and a
request names its recipient by the recipient's canonical DID. That touches
three boundaries at once — the DID's spelling, the envelope's admission, and
the transport that carries the envelope to one peer. A defect in any of the
three is a defect in the family, whichever crate it lives in.

## 2. Findings and their disposition

### 2.1 The identity lens (8 findings)

| id  | sev    | one-line statement                                                                                                                       | disposition                                                                          |
| --- | ------ | ---------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ |
| F1  | HIGH   | `StoolapDidRegistry::register_in_chain` performs no A5 check, so one key can be registered under two identities on any non-default chain | **closed** — the A5 consistency check is in the chain-scoped write path (`f333eb1f`) |
| F2  | MEDIUM | The storage test fixtures register a hash unrelated to the stored key, so **seven tests fail** (`register: HashMismatch`)                | **closed** — the fixtures derive their hash from their key (`f333eb1f`)              |
| F3  | MEDIUM | The vote path and the role-selection path use the **infallible** DID comparison, so an unreadable DID reads as "a different identity"    | **closed** — both use the fallible comparison (`f333eb1f`)                           |
| F4  | MEDIUM | TV-0874-8 is labelled "end to end" but only tests the vocabulary; its two end-to-end halves have no test anywhere                        | **closed** — the vote path and the role path each carry the half (`f333eb1f`)        |
| F5  | LOW    | `UnrecognizedShape`'s text describes _prefix_ discrimination, which RFC-0874 forbids                                                     | **closed** (`f333eb1f`)                                                              |
| F6  | LOW    | The registry module doc names a crate that does not exist                                                                                | **closed** (`f333eb1f`)                                                              |
| F7  | LOW    | The canonical/signature payload range is documented as 43–44; the code accepts 42–44                                                     | **closed** (`f333eb1f`)                                                              |
| F8  | LOW    | A test mock's `register_in_chain` override stores a `(hash, public_key)` pair with no A5 check                                           | **closed** (`f333eb1f`)                                                              |

### 2.2 The admission lens (13 findings)

| id   | sev    | one-line statement                                                                                                                                 | disposition                                                                                                         |
| ---- | ------ | -------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| F-01 | MEDIUM | `default_dispatcher()` is `pub` and built from the deprecated permissive config, so production wiring can still reach a dispatcher with no node id | **closed** — the helper is deprecated and its four call sites were migrated (`f333eb1f`)                            |
| F-02 | MEDIUM | Rule G5.12's "MUST report the misconfiguration at construction" is not implemented                                                                 | **closed** — the four node constructors are fallible and report `MissingIdentity` (`ce02becd`)                      |
| F-03 | MEDIUM | The receiver path can install a dispatcher whose `node_id` is `None`                                                                               | **closed** — the node id is a parameter of `dispatcher_for`, so such a dispatcher is not constructible (`ce02becd`) |
| F-04 | MEDIUM | `validate_canonical_did` accepts the retired base32 spelling that two doc comments say it rejects                                                  | **closed** — the retired spelling is refused before the codec is consulted (`f333eb1f`)                             |
| F-05 | LOW    | The A2 bullet claims `verify_all` verifies capability authorizations; Rule G5.10 says it does not                                                  | **closed** (`f333eb1f`)                                                                                             |
| F-06 | LOW    | The A4 bullet names the wrong source of the TTL ceiling                                                                                            | **closed** (`f333eb1f`)                                                                                             |
| F-07 | LOW    | The A7 bullet claims a defence RFC-0875 explicitly disclaims                                                                                       | **closed** (`f333eb1f`)                                                                                             |
| F-08 | LOW    | The `Raw` arm's comment promises a registration API the substrate does not have                                                                    | **closed** (`f333eb1f`)                                                                                             |
| F-09 | LOW    | `NonceReuse`'s doc names the wrong cache key                                                                                                       | **closed** (`f333eb1f`)                                                                                             |
| F-10 | LOW    | The TTL-ceiling docs name a struct that carries no ceiling                                                                                         | **closed** (`f333eb1f`)                                                                                             |
| F-11 | LOW    | `InvalidDid`'s doc cites an adversary analysis the check set disclaims                                                                             | **closed** (`f333eb1f`)                                                                                             |
| F-12 | LOW    | The envelope struct doc calls `from_did` the sender's canonical DID; the field carries the signature form                                          | **closed** (`f333eb1f`)                                                                                             |
| F-13 | LOW    | The authorization module doc presents `Authorization::Raw` as a live escape hatch                                                                  | **closed** (`f333eb1f`)                                                                                             |

### 2.3 The wiring lens (6 findings)

| id   | sev    | one-line statement                                                                                                                                                                                       | disposition                                                                                                                                                                                                                                          |
| ---- | ------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| W-01 | HIGH   | Rule G5.19's sender obligation is unimplemented: the only production sender of a `Named` envelope hands it to a recipient-blind transport, and the canonical-DID → node-id join has no production caller | **closed** — the transport can address one peer and fails closed with `PeerUnbound`; the router's forward resolves through the peer cache's join; the resolver's hop needs an injected peer directory and refuses every hop without one (`66ac1806`) |
| W-02 | MEDIUM | Three nodes install a dispatcher whose `node_id` is `None`, and the misconfiguration is never reported at construction                                                                                   | **closed** (`ce02becd`)                                                                                                                                                                                                                              |
| W-03 | MEDIUM | The "test-only" dispatcher helpers are neither test-only nor deprecated                                                                                                                                  | **closed** (`f333eb1f`)                                                                                                                                                                                                                              |
| W-04 | MEDIUM | The wallet crate doc claims a per-handler authorization verification that no handler can perform                                                                                                         | **closed** (`ce02becd`)                                                                                                                                                                                                                              |
| W-05 | LOW    | The wallet node's module doc counts four payload kinds where it serves five                                                                                                                              | **closed** (`ce02becd`)                                                                                                                                                                                                                              |
| W-06 | LOW    | The wallet node's module doc misnames the inbound path and understates it                                                                                                                                | **closed** (`ce02becd`)                                                                                                                                                                                                                              |

### 2.4 Two findings found after the fixes

The fixes themselves introduced two defects, found by running the tree rather
than by reading it, and closed in `0276cc94`:

- **The peer table's add path had been widened** to accept the retired bare
  hex form, because the load path canonicalizes. That was wrong in kind: the
  load path is a data migration and may rewrite what it finds; the add path is
  operator input and must not be silently rewritten. RFC-0873's table of
  accepted forms gives this artifact the canonical and signature forms only.
  The add path refuses the retired form again, and the mesh vector the
  widening broke passes again.
- **Three fixtures minted a DID that is not a DID** — a three-character
  payload in the capability mint vector, a spelled name in the L3 multi-node
  vector, and a made-up name in the paid-query vector. The canonical payload
  is 42 to 44 characters of base58btc. Each fixture now mints a canonical DID
  from a fixed seed, so it exercises the boundary it means to exercise.

## 3. The four items the survey left open

The survey that prompted this review named four things that were still open.
Each is now answered.

### 3.1 Three unclaimed RFC-0873 migration missions

`0873b`, `0873c` and `0873d` were unclaimed, with 33 unticked acceptance
criteria between them. All three are claimed and implemented:

| mission | what it did                                                                                                                                                                       | criteria | commit                 |
| ------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ---------------------- |
| `0873b` | the wallet's identity accessor, the identity index's version-2 migration (A6), the governance attestation's canonicalization, and the two registries                              | 13 / 13  | `591bd041`             |
| `0873c` | the vote ledger's canonical index, the binding store's re-keying, the nonce counter's namespace, the peer table, the spend ledger, the vault's boundary, and the ZK mint boundary | 12 / 14  | `9abad5be`, `0276cc94` |
| `0873d` | the reputation commands' readers and the document sweep                                                                                                                           | —        | `cd6a8610`             |

### 3.2 The wallet's pin and its recipient form

The wallet (`octo-wallet-ui`) is a **separate project**, and this review does
not touch it. What it does is state what the wallet needs from this
substrate, so that the next re-pin is a decision rather than an accident:

- the pin must name a revision that carries RFC-0872 through RFC-0876 and the
  review of that family. The revisions this review produced are `f333eb1f`,
  `ce02becd`, `66ac1806`, `9abad5be`, `591bd041`, `0276cc94` and `cc76c480`.
- the wallet must name its recipient on the named form (`RecipientRef::Named`,
  RFC-0876 Rule G5.18) and must derive the canonical DID itself, rather than
  reading a second spelling of one key out of the substrate.
- the pin is a **local** revision and is **not pushed** — see §6.

### 3.3 The unpushed pin

The wallet's pin is `git = "file:///home/mmacedoeu/_w/ai/cipherocto"`, because
the revision it names is on the local `next` branch of this substrate and is
on **no remote branch**. The wallet's `KNOWN-GAPS.md` records this, names the
revision, and gives the three mechanical steps to switch back to the remote
URL. Nothing was pushed in either tree, and this review changed nothing in
the wallet.

### 3.4 The two wallet specifications with no substrate answer

The wallet wrote two specifications the substrate had not answered: a
persistent spend ledger (v3.0) and a revocation that reaches peers (v3.0).
Both are now drafted **in full** as RFC amendments, in `rfcs/draft/`, each
stating which of the wallet's asks it accepts, which it declines, and why:

- **RFC-0862 v1.3.1** — the persistent spend ledger and the holder rule. The
  holder a paid query charges is the **author** of the request envelope; the
  author's canonical DID is the ledger's row key; the payload's holder field
  is a cross-check that can confirm but never redirect. The amendment also
  binds the author to its signature, which is what makes a derived holder
  sound rather than forgeable, and makes the drain site read the configured
  ledger exactly as the seed site already does.
- **RFC-0957-A2** — revocation authority and revocation convergence. The
  holder, the issuer, or a delegate may revoke, and nobody else. A revocation
  travels as a separate **signed** revocation record, verified by the peer
  before it is applied; the apply fails closed and the revocation is terminal
  in both directions of the sync. The revocation caveat's discriminator,
  `0x1A`, is allocated out of RFC-0965's reserved range.

Both drafts are drafts. Each needs its own multi-round review before it can
be accepted, and neither is accepted yet.

## 4. The ZK boundary and its vectors

RFC-0958's mint boundary owns the holder DID's form. The mint canonicalizes
before it computes the message root, records the old-to-new mapping in the
bundle, and refuses an unrecognized shape; the verifier compares canonically
rather than by raw string equality. RFC-0958 is amended to v1.8, and its
three JSON goldens changed by one holder DID each.

The eleven failing ZK vectors were caused by made-up holder DIDs — the new
boundary refuses a DID whose shape it does not recognize, and the fixtures
carried names such as `did:octo:holder-vector-tv1`. Each fixture now mints
a canonical DID from a fixed seed, and the RFC records the old-to-new
mapping. **The vectors' expected outcomes are unchanged**; only the fixture's
holder spelling moved.

## 5. Verification

- `cargo test --workspace` in the substrate: **489 test-result blocks, no
  failures**, exit 0.
- Clippy with `-D warnings` is clean for every crate this work touched:
  `octo-wallet`, `octo-cap-macaroon`, `octo-governance`, `octo-governance-core`,
  `octo-mesh`.
- The doc linters are green: the RFC anchor linter, the RFC type-reference
  linter, the doc-path linter, the markdown-table linter, the markdown-link
  linter, and the version-history-order linter.

## 6. Known failures and states that are not the tree's fault

| item                                           | what it is                                                                                             | why it is still so                                                                                                                                                                                |
| ---------------------------------------------- | ------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `octo-transport`'s three `bootstrap::tests::*` | pre-existing failures in a crate that is an excluded workspace member with its own `[workspace]` table | out of the substrate workspace's test run; untouched by this work                                                                                                                                 |
| `quota-router-core --all-features`             | two mutually exclusive feature sets (`litellm-mode`, `any-llm-mode`)                                   | the crate's own feature design; the default-feature build is green                                                                                                                                |
| the wallet's pin                               | a local, unpushed revision in a **separate project**                                                   | the substrate's `next` branch has not been pushed, by the user's instruction; the wallet's `KNOWN-GAPS.md` records the state and gives the switch back. This review changed nothing in the wallet |
| the two draft amendments                       | RFC-0862 v1.3.1 and RFC-0957-A2                                                                        | drafts; each needs its own review before acceptance                                                                                                                                               |

## 7. What is still open

1. **The vault's data migration** (`0873c`, two criteria). The vault's
   _boundary_ rule and its canonical vault-id derivation are in. The
   _migration_ is not: the `vaults` table has no writer that fills the row —
   its only writer writes three of the ten columns — so there is no row to
   re-key. The mission names this and says why.
2. **The abort-as-a-whole property** (`0873c`, one criterion). It depends on
   the migration above: a migration that aborts must leave nothing half
   written, and that cannot be demonstrated until there is something to
   write.
3. **Production peer-addressed forwarding.** The transport can address one
   peer and the quota router's forward resolves its destination through the
   peer cache's join. The DOT/TCP adapter has no per-peer routing, so a
   production forward to a named peer fails closed rather than falling back to
   the fan-out. The fan-out is not a fallback: it delivers to peers the rule
   does not name.
4. **The resolver's hop.** The hop requires an injected `PeerDirectory`. A
   deployment supplies the knowledge it has; without a directory the resolver
   refuses every hop.
5. **The mission's mis-cited vector.** `0873b`'s last criterion cites
   "RFC-0873 TV-0873-6 (the migration is idempotent)". **TV-0873-6 is "a
   legacy operator DID still binds"**; the idempotence vector is **TV-0873-7**.
   The criterion is implemented and the test is named for the vector it
   implements (`tv_0873_07_the_wallet_index_migration_is_idempotent`). The
   citation is left wrong on purpose: correcting it would silently rewrite a
   criterion a reviewer signed off against.
6. **The two draft amendments** each need their own multi-round review.

## 8. The lens reports

The three lens reports are committed beside this record, in full, so that a
reader can check the findings rather than take the table's word for them:

- `docs/review/2026-11-27-rfc-0872-family-r1-admission.md`
- `docs/review/2026-11-27-rfc-0872-family-r1-identity.md`
- `docs/review/2026-11-27-rfc-0872-family-r1-wiring.md`

## 9. Related records

- `missions/claimed/0873b-wallet-identity-did-migration.md`
- `missions/claimed/0873c-keyed-index-and-primary-key-migrations.md`
- `missions/claimed/0873d-reputation-commands-and-doc-sweep.md`
- `rfcs/accepted/networking/0873-did-string-forms-and-migration.md` (v1.7, v1.8)
- `rfcs/accepted/proof-systems/0958-zk-capability-subclass.md` (v1.8)
- `rfcs/accepted/networking/0862-writer-election-bootstrap-v130.md` (v2.0.13)
- `rfcs/draft/` — the two amendments the wallet asked for

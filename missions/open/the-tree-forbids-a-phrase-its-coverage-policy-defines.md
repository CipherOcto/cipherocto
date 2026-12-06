---
name: the-tree-forbids-a-phrase-its-coverage-policy-defines
description: "CLAUDE.md forbids describing this tree's code as production code and says the correct phrasing is code outside tests, while docs/coverage-policy.md defines production code as a term of art for non-test code and uses it in its Goal, its Measurement section and three of its five rules. The phrase appears 257 times across 113 missions, 74 times across 35 RFCs and 214 times across 128 Rust files, and no gate in the tree reads for it. A textual sweep would corrupt four legitimate classes, so this is a decision about which term is canonical plus a gate that can tell the difference."
metadata:
  node_type: mission
  type: specification
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
---

# Mission `the-tree-forbids-a-phrase-its-coverage-policy-defines` v1.0

## Status

Open. Filed 2026-12-06, during the consolidated pass over the missions this
session touched. Two of the six missions corrected in that pass used the
prohibited vocabulary, and checking whether that was local drift turned out to
measure a tree-wide one.

## The conflict

**This is not a typo in one document. Two rules in this tree disagree, and each
is load-bearing in its own document.**

`CLAUDE.md`, under §The Tree Is Pre-Production — No Backwards Compatibility,
states that there is no production code in this tree, that describing anything
here as "production code", "the production path" or "in production" is an
error, and that the correct phrasing is **code outside tests**. It gives the
worked example that "no production code installs a snapshot" should be written
"no code outside tests installs a snapshot". It exempts one sense explicitly:
**the production scenario** keeps its meaning, as the deployment that does not
exist yet and that forward-engineering is written against.

`docs/coverage-policy.md` defines the phrase as a **term of art** and uses it
normatively:

- **Goal** — "Every production `.rs` file in the workspace must have 100% line
  coverage … no production code path is untested."
- **Measurement** — "Tarpaulin measures line coverage of production code.
  `#[cfg(test)]` modules are excluded by default."
- **Rule 1** — "No production code without tests."
- **Rule 2** — "Tests must run production code, not parallel implementations."
- **Rule 4** — "PRs that add production code must include tests."

The Measurement sentence is the sharpest form of the disagreement: it defines
"production code" as **exactly** the thing `CLAUDE.md` says to call "code
outside tests". The two documents are not using the word in different senses —
they are naming the same set of files, and one of them forbids the name.

**What makes the fix cheap, and was checked rather than assumed.** The coverage
policy's own enforcement is **commented out**: its CI snippet ends with a
disabled `if (( … ))` threshold check, and every row of its thresholds table is
below target. So no gate in the tree depends on the phrase, and renaming it
costs a document edit rather than a pipeline change. That is the opposite of the
usual shape, where a term is load-bearing because something executes it.

## The measured surface

Counted over the phrase set `production code`, `production path`, `production
caller`, `production implementation`, `in production`, `production node`,
`production crate`, `production entry point` and `deployed path`, matched
case-insensitively:

| Surface                                        | Occurrences | Files |
| ---------------------------------------------- | ----------- | ----- |
| `missions/`                                    | 257         | 113   |
| `rfcs/`                                        | 74          | 35    |
| `crates/` and the rest of the workspace, `.rs` | 214         | 128   |

These are **upper bounds on the finding, not the finding**. The counts include
every legitimate use below, and the split between the prohibited and the
legitimate classes is precisely what this mission exists to decide. An
occurrence count quoted as a defect count would be the same mistake as reading a
citation without opening the file.

## Four classes a textual sweep would corrupt

Each was read in the file rather than inferred from the count, and each is
quoted from the tree.

**1. The exempt production scenario, and forward-engineering written against
it.** `zk-verifier`'s stub-verifier error carries the text "BLAKE3 stub verifier
disabled in production build … in production, deploy `libstwo_sys.so` for real-zk
STWO", and its module notes say the stub "is not allowed in production builds
(where `libstwo_sys.so` is expected to be present)". This is the exempt sense
doing exactly the work the exemption exists for: stating what the mechanism will
be and what would have to be true for it to be safe, against a deployment that
does not exist. **A sweep would delete the tree's forward-engineering.**

**2. A release-versus-development build distinction, which is not a deployment
claim.** The same crate gates the stub behind `--features allow-stub-verifier`
and refuses it otherwise. "Production build" there means **not a dev build with
that feature on** — a property of `cargo`'s feature flags that holds today, in
this tree, with no deployment anywhere. `CLAUDE.md`'s rule targets a claim about
deployment; this is a claim about a feature gate.

**3. Identifiers and assertion strings, where a sweep is not merely wrong but
destructive.** `octo-cli`'s error module has a test helper whose **variable** is
named `production`, holding the source with every test-only region removed, and
its assertions read strings such as "capability.rs production path must contain
a call to …". Rewriting the vocabulary there would break a passing gate while
"fixing" prose. `ProductionCapabilityVerifier` is a **type name** with 21
occurrences across 6 files in four crates — `quota-router-core`,
`octo-wallet`, `octo-cap-macaroon` and `octo-cli`. A type name is a different
question from prose, and it is an API change.

**4. Other systems, plainly not this tree.** `docs/research/` describes Zcash,
Ethereum Layer 2 and StarkNet as "deployed in production". Those sentences are
true statements about other people's software.

## The prohibited class, and what it should say instead

These are the occurrences the rule is actually about — a claim that this tree's
non-test code is production code, where the sentence means only "outside
`#[cfg(test)]`":

- `octo-cap-zk`'s note that "**nothing in production calls them**", which means
  nothing outside `#[cfg(test)]` calls them.
- `octo-cli`'s "the **PRODUCTION path** (excluding `#[cfg(test)]` blocks, which
  is where the surviving `try_active_identity` test stub lives)" — the
  parenthetical already says what the word means, which is the tell.
- `octo-cli`'s "the probe is not production code", meaning it is not non-test
  code.
- The eight occurrences in mission `0009-cg-key-revocation-is-never-checked-at-verify-time`,
  including a table column headed "Enforced in production?" and a description
  field saying "no production path calls `is_revoked`". The measured fact in all
  of them is "every call site is a test".
- The two missions corrected in the consolidated pass, one of which said "no
  deployed node calls the root yet".

**The correction is mechanical once the term is chosen**, and the reason to
choose deliberately rather than sweep is that four of the five classes above
survive a sweep untouched or get corrupted by it.

## Why no gate reports it

**No gate in this tree reads for vocabulary.** The ten doc lints check paths,
links, tables, type references, asserted identity, version-history order and
frontmatter; actionlint checks workflows; clippy and `cargo fmt` check Rust; and
prettier checks formatting. None of them has a notion of a forbidden phrase, so
this is **a class of defect no gate looks for** — the same shape as
`three-crates-declare-tracing-and-use-it-nowhere`, where the defect was real and
Cargo could not see it either.

## What this mission must do

1. **Decide which term is canonical**, and make both documents say it. The
   candidates are "code outside tests" / "non-test code" (`CLAUDE.md`'s
   position) and "production code" as a defined term (the coverage policy's).
   The coverage policy's enforcement is commented out, so nothing executes the
   phrase and the rename is cheap — but the coverage policy's **Rules** are
   normative prose a contributor reads, so the decision has to state what
   replaces the term in each of its four uses without losing the
   `#[cfg(test)]`-exclusion meaning that Measurement carries.
2. **Decide whether `ProductionCapabilityVerifier` is renamed.** It is a type
   name in 6 files, and the rule's intent — do not imply a deployment that does
   not exist — arguably reaches it. But renaming a type is an API change across
   three crates, and this mission should not fold that into a vocabulary
   correction without deciding it separately.
3. **Decide whether a gate should exist, and what it may never fire on.** A
   check that greps for the phrase is trivial to write and useless as written:
   against this tree it would report the forward-engineering in `zk-verifier`,
   the feature-gate prose, the identifier in `octo-cli`, the type name, and every
   sentence about Zcash. **A gate that cannot pass is not a gate**, so the
   allowlist is the substance of the decision, not a detail of it.
4. **Do not sweep on inference.** The counts above are occurrence counts. Any
   change must be made per occurrence, against the file, with the four classes
   above in hand.

## Acceptance

- One term is canonical, and `CLAUDE.md` and `docs/coverage-policy.md` both use
  it, with the coverage policy's `#[cfg(test)]`-exclusion meaning preserved.
- If a gate is adopted, its false-positive rate is **measured against this tree
  before it is made blocking**, and the measured number is recorded. A gate that
  reports hundreds of legitimate occurrences is not a gate.
- No identifier, type name or assertion string is changed by a vocabulary
  correction.
- The prohibited class is corrected where it is live, and the four legitimate
  classes are left alone — verified per occurrence rather than by count.

## References

- `CLAUDE.md` §The Tree Is Pre-Production — No Backwards Compatibility, which
  forbids the phrase and exempts the production scenario
- `docs/coverage-policy.md` — the Goal, Measurement and Rules 1, 2 and 4 that
  define and use it
- `missions/open/three-crates-declare-tracing-and-use-it-nowhere.md` — the same
  class of finding: a defect no gate in this tree looks for
- `missions/open/0009-cg-key-revocation-is-never-checked-at-verify-time.md` —
  the densest live instance of the prohibited class

## The phrase is in the tree's tooling, not only its prose

Checked rather than assumed, because a term that appears only in documents can
be renamed by editing documents. **It appears in the names of executable gates,
and in a lint's own vocabulary** — which changes what the decision in item 1
costs.

**1. Gate names carry it, and one is a test function the harness runs by exact
name.** `scripts/mutate-zk-guards.py` names gates
`no_production_code_calls_a_placeholder_decoder`,
`only_the_issuing_nodes_build_a_holder_record_in_production` and
`every_verifier_trait_has_a_production_implementation_or_is_accounted_for`.
The first is not only an identifier: the harness invokes it as
`cargo test -p octo-cli --test security_regressions
no_production_code_calls_a_placeholder_decoder -- --exact`, so it is the **name
of a test function** in `octo-cli`'s security regressions, selected by exact
match. **A rename that missed the harness would silently stop running a
mutation check** rather than failing loudly — the worst way to break a gate. The
same file's comment observes that "a recorded 'no production impl' set that
drifts is a false claim", so the tree already treats the phrase as load-bearing.

**2. A lint operationalizes it.** `scripts/lint-sync-allowlist.py` has a
`production_ddl_sites()` helper and a notion of "the production Rust sources of
a crate", meaning the non-fixture, non-test sources. That is the coverage
policy's sense again, this time in code: **production = not a fixture and not a
test**.

**3. No lint reads for the phrase.** Every file in `scripts/` was searched with
a **word-bounded** pattern, which matters: an unbounded search also matches
`reproduction`, and a vocabulary gate built on one would report it. The real
occurrences are the two items above, four prose uses in the mutation harness
(including "must never reach a production build", which is the legitimate
release-versus-dev class), and two baselines whose every hit is the **filename**
of an RFC whose title contains the word. None of them is a check for the
vocabulary.

**So item 1's decision reaches further than prose.** If "code outside tests"
becomes canonical, the gate names, the lint's helper and the coverage policy's
four uses all move, and the gate names must move **together with** the
harness's references to them. If the term of art is kept instead, `CLAUDE.md`'s
rule needs restating so that it forbids the _deployment claim_ rather than the
word — which is the reading its own worked example supports, since "no
production code installs a snapshot" is wrong because it implies a fleet, not
because "non-test" is the wrong set of files.

**This is why the mission does not sweep.** A textual sweep would rename gate
identifiers out from under the harness that invokes them, and would rewrite a
lint's internal vocabulary, while leaving the four legitimate classes untouched.
The count is the reason to decide; it is not the fix.

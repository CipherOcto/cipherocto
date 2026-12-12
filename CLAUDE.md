# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Architectural Principles (Apply from Project Start)

Generic SE principles that guide any new RFC, mission, or crate. Full reference:
[`docs/architecture/design-principles.md`](docs/architecture/design-principles.md)
— read it before designing a new type, trait, crate or RFC. It carries
§Extension over enumeration, §Toolbox not a single design, the layer table and
the reference conventions, and it is the document the RFCs cite by section name.

### Rust crate-level stability (match crate stability to design depth)

| Layer | Scope                                                      | Stability                                    | Evolves when                        |
| ----- | ---------------------------------------------------------- | -------------------------------------------- | ----------------------------------- |
| **A** | Crypto primitives + canonical encoding + semantic policies | RFC-frozen, semver-major only (years-stable) | PQC migration (years)               |
| **B** | Identity substrate + transport + cable + wallet-core       | RFC-driven, additive only (years-stable)     | New RFC adds feature                |
| **C** | Specialized nodes (one per node role)                      | Per-RFC                                      | New node type = new RFC + new crate |
| **D** | Transport adapters (BLE/USB/TCP/QUIC/HID/...)              | Per-adapter                                  | New adapter = new crate             |
| **E** | User extensions + capability variants                      | Per-extension                                | New ext = new crate + register      |

Layer direction: A → B → C → D/E. Never the reverse. Layer B depends on A (stable substrate); Layer D depends on B (transport trait); Layer E registers into B (registry pattern), doesn't depend on it. Audit question for any new crate or dep: which layer? Does the dependency direction respect the layer model?

**Why this works** — Crypto + identity survive 10-year migrations (PQC, key format evolution); business logic (capability variants, node specializations, user extensions) churns monthly without breaking crypto. The model survives cryptographic-curve transitions by isolating the blast radius to Layer A only.

### User extensibility (per-extension crates + registry)

- Define trait in core: `CapabilitySpec { type_id, validate_witness, ... }`
- Each extension = own crate implementing the trait
- Registry in core: `HashMap<TypeId, Arc<dyn Trait>>`
- Extensions register at startup (init fn, feature flag, or compile-time)
- Core code dispatches via registry lookup; core unchanged when new extensions land

### Extension over enumeration (no central enums)

For types with infinite extension surface, use **typed-discriminator + Raw escape hatch**, not central enums. UUID discriminator (128-bit) per type, RFC-allocated namespace + user extension range. Old code fails-closed on unknown discriminators. Enums are upgrade-hostile — every new type becomes a central edit + cross-crate review.

### Core engineering principles (always)

> **Section refs not line refs** — these principle descriptions reference other RFCs/sections by §section_name or symbol, NEVER by file:line. The same rule applies to principle references themselves (see §RFC Reference Conventions (Reaffirmed) below).

1. **Separation of concerns** — each module owns ONE thing; don't conflate parsing/verification/decision/dispatch/policy.
2. **Stable Abstractions Principle** — abstractions depend on stable things, not the reverse. Primitives stable; business logic churns.
3. **No premature coupling** — caller should not reach into callee's dependencies (storage, business state). Go through a protocol boundary.
4. **Open/Closed** — open to extension, closed to modification. New types added without central enum edits.
5. **Dependency Inversion** — depend on abstractions (traits); the side owning data owns the impl.
6. **Interface Segregation** — small focused traits > god-traits.
7. **No god-objects** — split multi-concern structs early (before ~3k lines).
8. **Composition over inheritance** — `Vec<TypedVariant>` with logical-AND semantics for multi-mechanism composition. Inheritance is upgrade-hostile; composition lets new variants land without touching the core type.
9. **Push complexity to edges** — core stays simple; boundaries handle environment messiness.
10. **Discipline at first call site pays off** — don't bypass an abstraction "just once". The second bypass becomes pattern; the third makes the abstraction dead code.
11. **No parallel abstractions** — use existing primitive (general transport, general codec, general identity), don't invent parallel. Parallel abstractions duplicate adapter code and create two health-check systems.
12. **Storage is not a protocol** — direct storage coupling forces business-rule replication. Use typed query/response boundary.
13. **Attenuation invariants cross boundaries** — type-level invariant in module A still enforced by module B consuming A's output.

## Project Overview

CipherOcto is a planned next-generation private AI assistant platform designed to run across local infrastructure, private cloud, edge deployments, and hybrid blockchain networks. The mission is to build a sovereign intelligence layer where AI agents can reason privately, execute autonomously, coordinate securely, and operate anywhere.

## The Ocean Stack (Conceptual Architecture)

```
User / Organization
↓
CipherOcto Assistant 🐙 (Intelligence Layer)
↓
Agent Orchestrator
↓
Secure Execution Runtime 🦑 (Execution Layer)
↓
Hybrid Network Mesh 🪼 (Network Layer)
(Local Nodes + Blockchain Verification)
```

Design philosophy: **many agents, one intelligence**

## Module Surface

The conceptual module set, and where each one lives in the tree. Implementation state is not recorded here — read `missions/`, `rfcs/`, and `git log` for that.

| Module                  | Home                                                  |
| ----------------------- | ----------------------------------------------------- |
| Assistant Core          | conceptual; no dedicated crate yet                    |
| Agent Runtime           | `octo-runtime`                                        |
| Local Inference         | conceptual; no dedicated crate yet                    |
| Secure Execution        | `octo-runtime`, `octo-runtime-transport-*`            |
| Node Identity (OCTO-ID) | `octo-ident`, `octo-ident-storage`, `octo-wallet`     |
| Hybrid Blockchain       | `octo-network`, `octo-mesh`, `octo-coordinator-types` |
| Developer SDK           | `octo-cli`, `quota-router-pyo3`                       |
| Deployment Toolkit      | `scripts/`, `octo-cli` node images                    |

## Documentation Structure

Key documentation is in `/docs`:

- `01-foundation/whitepaper/v0.1-draft.md` - Comprehensive whitepaper covering the trust & reputation architecture, autonomous market layer, and data sovereignty via data flagging
- `04-tokenomics/token-design.md` - Detailed multi-token economy design with role-based tokens (OCTO sovereign token + specialized role tokens)
- `architecture/zk-stwo-cairo-executable-recipe.md` - **How to compile a Cairo circuit into a real STWO proof.** The recipe for the Cairo executable ABI (`compile_executable` → `Executable::new` → `Program::new_for_proof` → calldata via `CairoHintProcessor.user_args` → `adapt` → `prove_cairo` → `verify_cairo`), the verified toolchain versions, and the two undocumented traps: `PublicSegmentContext` must mirror the _declared_ program builtins, and a Cairo `assert!` does not trap under cairo-vm. Also required by Stoolap — see §Relating this to Stoolap in that doc.

## Core Architectural Concepts

CipherOcto-specific manifestations of the **§Architectural Principles** above. When in doubt, defer to the principles.

### Data Flagging System

Every dataset/interaction is tagged with privacy levels:

- `PRIVATE` - Encrypted, local-only, never enters marketplace
- `CONFIDENTIAL` - Restricted to trusted agents
- `SHARED` - Allowed marketplace access
- `PUBLIC` - Monetizable dataset

### Proof of Reliability (PoR)

Trust emerges from:

- OCTO-ID (persistent identity)
- Stake (economic commitment)
- Performance (measurable outcomes)
- Reputation Score (long-term trust)
- Social Validation (ecosystem feedback)

### Multi-Token Economy

- `OCTO` - Sovereign token for governance, staking, settlement
- Role tokens (OCTO-A, OCTO-B, OCTO-O, OCTO-W, etc.) - For specialized providers

### Dual-Stake Model

Every participant stakes both OCTO (global alignment) + Role Token (local specialization) to prevent role tourism.

## `validate_cites.sh` is user-initiated only

**`scripts/validate_cites.sh` is never run automatically.** Not by a hook, not
by a workflow, not by CI, not by another script, not by a harness, and not by
an agent as part of a routine check. It runs only when the user asks for it.

This is a standing instruction, not a preference.

| Rule                                                                             | Why it is easy to break              |
| -------------------------------------------------------------------------------- | ------------------------------------ |
| Never add it to a `.github/workflows/` file                                      | A workflow step looks like free CI.  |
| Never call it from another script or harness                                     | It is one line and looks harmless.   |
| Never include it in a routine or battery check an agent runs without being asked | It is the slowest check in the tree. |
| Never install it as a hook                                                       | Hooks run with no human present.     |

If a check needs it, ask first. The three `validate_cites/*` cases in
`scripts/mutation-verify-doc-guards.sh` are opt-in behind `--with-cites` for
this reason, and the harness announces that they were skipped.

`scripts/classify_validate_cites.py` is unaffected: it reads a saved output file
and never runs the validator itself. Using it still requires a human to have run
the validator deliberately.

## RFC Process

RFCs follow the process defined in `docs/BLUEPRINT.md`. Key stages:

| Stage        | Location         | Purpose                                    |
| ------------ | ---------------- | ------------------------------------------ |
| **Planned**  | `rfcs/planned/`  | Placeholder, defines concept and scope     |
| **Draft**    | `rfcs/draft/`    | Full specification, working implementation |
| **Accepted** | `rfcs/accepted/` | Approved, stable specification             |
| **Archived** | `rfcs/archived/` | Rejected, superseded, or deprecated        |

**RFC Referencing rule:** When referencing RFCs in prose, cross-references, changelogs, and approval criteria — use only the number. Never include status, version pins, or metadata. Example: `RFC-0909` not `RFC-0903 (Accepted v63)`.

**Why:** Status/version in references causes sync bugs and verbose noise. Only the RFC's own Status header and version history table carry version info.

See §RFC Process above for the full lifecycle detail.

## Fix Protocol — enforced when a fix is made, not by a hook

**Any change that alters what an implementer must build, compute, encode, compare or refuse requires a fix record before it is committed.** This is enforced by the agent's own workflow, not by a git hook: the record is created, filled and validated as part of doing the fix.

```bash
python3 scripts/fix-protocol.py new <date>-<slug>     # scaffold, incomplete by construction
python3 scripts/fix-protocol.py check                 # must be run before committing
python3 scripts/fix-protocol.py verify-quotes         # every authority_quote read back from its source
python3 scripts/fix-protocol.py self-test             # proves the validator can fail
```

Records live in `docs/05-process/fix-records/` and are committed **in the same commit as the fix**. The validator reads no RFC prose and runs no regex over any corpus — it checks the model of the fix, so it cannot fail the way a phrasing gate does.

A record states, for the mechanism being changed:

| Field               | What it forces                                                                                                                                                                     |
| ------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `acceptance`        | a property of the mechanism, stated **before** editing — not "the finding's site reads correctly"                                                                                  |
| `acceptance_test`   | **how that property was tested**, not restated. A property nobody tested is an assertion                                                                                           |
| `cases`             | the value space: every case the mechanism must handle (first, normal, boundary, absent, refusal)                                                                                   |
| `closure`           | the closed set the claim ranges over, the derivation that produced its members, what that derivation yielded, and the members themselves — **every member named by a swept site**  |
| `closure.layers`    | each kind of implementation the rule binds, naming either the mechanism all its implementations share (`shared_mechanism`) or each implementation individually (`implementations`) |
| `falsification`     | each refusal the mechanism adds: the case whose branch the witness reaches, the check, the witness, and what happened when the check was deleted                                   |
| `symbols`           | every symbol in every rule resolved to bytes / a value / a source / a decision, with an authority                                                                                  |
| `defect_class`      | what **kind** of defect this was, named as a class rather than as this instance                                                                                                    |
| `class_sweep`       | where else that **class** lives in the document, each with its own `method` and `finding`                                                                                          |
| `surface_added`     | every normative surface the edit **creates or widens**, each attacked against the post-edit text                                                                                   |
| `sweep_method`      | how the sweep was **derived**. Grepping for the phrasing just written cannot find the claim in other words                                                                         |
| `objects_touched`   | the objects the edit touches; each must be covered by a sweep site, whatever claim that site makes                                                                                 |
| `sweep`             | every site asserting **or consuming** the claim, each with its own `object`, `method` and a reason when unchanged                                                                  |
| `conflicts_checked` | every other rule constraining the same object; an `incompatible` verdict fails the record                                                                                          |
| `divergence`        | could two implementations holding identical inputs reach different outcomes? `yes`/`unknown` fails                                                                                 |

Three rules inside those fields, each one a defect that passed the old validator:

- **`symbols[].kind` is `construction` or `predicate`, and every symbol carries `authority_quote` — a quoted sentence, not a line range.** A line range can be cited without ever being read, and a cited range had contradicted the very claim it was cited for. A predicate is any noun phrase a verifier must evaluate to apply the rule; a condition in a table row is a predicate, not prose. A case with no predicate symbol must say so in `predicates_note`.
- **`conflicts_checked[].counterexample` is required for a `compatible` verdict** — the bypass that was actually attempted and why it failed. A verdict recorded without attempting the bypass is a guess.
- **`sweep_method` and `sweep[].method` describe derivation, not search.** The author knows where they wrote; the record must state how the sites were found independently of that.

**The three fields added after three rounds of recurrence, and why.** Every record passed the validator and every independent read still found new Substantive defects — 5, then 2, then 2. Two patterns explain it, and both are structural rather than careless:

- **`defect_class` + `class_sweep` exist because the fix reproduces its own defect class.** The fix for "a caller supplies unbound ids" was "the method cannot check it, so the caller MUST supply the right id"; that produced "the method cannot check it, so the boundary MUST enforce it"; that produced "the boundary MUST is unsatisfiable". Three generations of one move. The same happened with unevaluable noun phrases: "the anchor's proven prefix" was replaced and "the pruned end" appeared in the same paragraph one round later. The fix is authored by the same mental model that produced the defect, and naming the class is the one thing that model does not do by default.
- **`surface_added` exists because the defect is in the repair's side effects, not the repair.** Every Substantive HIGH in those rounds sat on a surface the fix added — a widened signature, a new MUST, a new error variant — never on the claim being repaired. And `conflicts_checked[].counterexample` is attempted against the mechanism as it stood **before** the edit, which the edit then deletes, so the new surface was never attacked. A `kind: must` surface must name its `party`, what that party **holds** (`party_holds`), and the object it holds (`party_holds_object`), which must be one the record declares in `objects_touched`. The validator checks those three things and refuses a `party_holds` that opens with a negation. It does **not** decide whether a MUST is satisfiable — a party can name an object it holds and still be unable to act on it, and the validator cannot tell. Naming an object the party does not control is a defect the record must catch by reading, not one the gate catches.
- **`objects_touched` exists because defects are object-shaped and sweeps were claim-shaped.** A claim is an infinite set of rephrasings; an object is finite and nameable. Two sites asserting that `ChainId` keys "the registry's rows" survived because they made no claim the claim-shaped sweep was looking for.

**The rules added after the fourth round, and why.** The fourth round's defects were not in the enumeration; they were in the evidence for it and in the tests that were supposed to prove the rules worked.

- **`authority_quote` is read back from its source, not trusted.** `verify-quotes` resolves every symbol's `authority` to a file in the tree and checks the quote appears in it. Three of the seven quotes on the first record written to this schema were not verbatim, and the record's author believed they were; the belief came from having written the quote, not from having read the source. The check normalises whitespace and markdown decoration only — backticks removed, balanced `**bold**`/`*italic*` unwrapped. Underscores and unbalanced asterisks are left alone because they occur inside identifiers, and stripping them would let a quote match a different symbol than the one it names. A paraphrase still fails.
- **`verify-quotes` is strict on pending records and informational on landed ones.** A landed record was verified when it was committed; the RFC it cites has since moved, and seven quotes in this tree now cite text a later revision changed. Failing those would couple the gate to the live corpus, so a genuinely completed sweep could never pass again. Landed drift is printed, not silently passed — it means that record's authority can no longer be re-read from the current tree.
- **A new validator rule must be falsified against the phrasing the defect actually took.** A rule that can fail on a synthetic shape is not a gate against that defect. The first `party_holds` check rejected the literals `nothing`, `none` and `-`, passed its own self-test, and then let through `"no mapping to resolve against"` and `"two ids the text says are equal"` — the two historical defects in the RFC's own words. Every fixture in `REGRESSION_FIXTURES` now names the **rule** it expects to fire, and the self-test fails when a fixture is rejected by some other rule; a fixture that asserts only "some problem exists" passes whenever any rule fires, which is how the `two ids` fixture was passing for a reason it did not state.

**What the lens found in the change that added those three, and what it cost.** The fourth lens read the uncommitted verifier and returned FAIL. Every finding was a defect in the mechanism, not in the prose:

- **A section anchor was parsed and discarded.** The quote was matched against the whole file, so a quote lifted from a version-history row verified for an authority claiming a section that does not contain it — and the anchor `§R99`, which names no section at all, verified `ok`. `verify-quotes` now resolves the anchor to its span (a heading whose leading token is the anchor, or a numbered bold item) and requires the quote to be inside it. An anchor that names no section is `unreadable`, not `ok`. The same defect was present in the record this change was written for: its `§R4` citation pointed at a sentence that appears only in RFC-0984's v0.3.8 version-history row, and the whole-file matcher had called it verified.
- **A one-word quote verified against any document.** Substring semantics over a whole file mean `the` matches everything. A quote must now be at least four words and twenty characters, or it is `unreadable`.
- **The coverage gate could not see a rule that was not a top-level key.** It compared the canonical record's keys with the fixture table, so a requirement added to a sub-object shipped with no fixture — and `authority_quote`, the rule this change adds, was in exactly that position. The gate now reads the requirement calls out of the validator's own source, and fails when a required **key** has no fixture. The scan reads docstrings too, so an example written as a requirement call counts as a requirement; that is the correct failure direction. The gate is keyed by name, not by rule: it sees that `status` is tested, not that every rule over `status` is.

**What the fifth lens found, and what it cost.** The fifth lens read the change the fourth lens had demanded, and the same class of defect was in it again — in the mechanism, not the prose:

- **A section anchor resolved to the wrong section.** The resolver keyed a heading by its first word and kept the first match, so `§Phase 2` resolved to Phase 1: a quote from one section verified against another, and the genuine sentence of the second section was reported absent. The resolver now indexes a heading by its **label** (`Phase 2` from `Phase 2: Regimes`, `R4` from `R4 — the registry…`), indexes a heading's leading word only when it is unambiguous, and matches the longest identifier the anchor starts with. The same defect class as before — a quote lifted from somewhere else verifying against a citation that names somewhere else — in a new shape.
- **The coverage gate still could not see a kind of requirement.** It scanned `_text` and `_req` calls, so a rule checking a value against an enum shipped untested: adding a new enum member left the self-test green. The scan now reads the enum checks too, and the sentence claiming the gate covers "a requirement" was corrected to "a required key" — the overclaim was the finding.
- **A rule was parked under a Drift label.** RFC-0985 §C9.2 refused a move to an extension id whatever the regime, while RFC-0984's per-regime table says no party refuses under `ChainFixed`. The record filed that as Drift on RFC-0985's own claim and left it unedited — but RFC-0985 is in that record's own documents list, so the rule was the batch's own defect, and §C9.2 was the **enforcement point** of the strength the batch withdrew. **A Drift is a falsehood in a document this round does not edit.** The rule is now scoped to the two regimes where a document chooses its own policy, §C9.2.1 states the `ChainFixed` case, and §Error Handling's row is scoped to match.
- **Two rows of one table gave different answers for one mechanism.** RFC-0984's §Motivation table said the `Scope binding` row's downgrade risk was `none` while the sibling `Governance-mapped scope` row said `mitigated`, after the batch made the mapping chain configuration. Two rows of a table are one claim about one mechanism; a sweep that visits one and not the other has not swept the table.
- **The `two ids` fixture passed for the wrong reason.** It is now a documented limit in `KNOWN_LIMITS` instead: the wording of `party_holds` is not judged, only the object it names. The self-test fails if a documented limit stops being a limit, so the boundary cannot drift silently.

The validator's only power is checking that a value exists; it is a syntactic check over a semantic artifact, and five records that passed it carried defects. Exit 1 means the fix is committed but **not** complete, and the record names why — report that to the user rather than describing the fix as done. Exit 2 means unverifiable; an unreadable or unparseable record is never a skip.

**The rules added after the sixth round, and why.** The recurrence analysis found the pattern underneath all six rounds: every defect a presence check could not see was a thing that was **present but in the wrong place** — a quote that was in the file but not in the cited section, a rule that was present but regime-unconditional, two ids that were present and equal. The protocol's fields were all presence checks, so they grew more of what could not see the defect class. These five rules move the centre of gravity from _is it there_ to _is it the right one_.

- **Each added surface states its proposition** (`purpose`; the proposition the rule establishes is in `RULES`). A record that names a surface without saying what it is for cannot be checked by anyone but its author, and the author is the party with the defect.
- **Each case states the qualifiers its rule holds under, and each swept site states the rule it restates and whether it carries that rule's qualifiers** (`scope`, `rule_subject`, `qualifiers_present`; the propositions are in `RULES`). A sweep derived by searching for the withdrawn wording cannot find a site that states the rule's subject without the rule's qualifiers, and that is the site the sweep missed twice in one round: a regime-unconditional refusal, and a table row disagreeing with its sibling about one mechanism. The answer lives on the sweep entry itself — it was a second list first, and the second list was a defect: the two had to agree on the site strings, the rule that made them agree was checked in one direction only, and a spelling difference made a legal record fail.
- **Each class sweep entry states the class of what it found** (`class`; the proposition is in `RULES`), and **Drift cannot hide in a document the record edits**. Drift is a falsehood in a document this round does not edit; a finding in a document the record names among its own is the record's own defect, and filing it as Drift was a way of parking it. The validator now refuses that — and `out_of_scope` carries the same rule: a note that names a place the record's own sweep marks changed is refused, because a record cannot both decline to edit a place and edit it.
- **The coverage gate is over rules, not keys.** `RULES` names, for every requirement the validator enforces, the proposition it establishes — so the propositions live in the code and this document does not restate them. The gate fails when a requirement states no proposition and when a proposition names no requirement — both directions, because either one silently narrows what the gate can see. Every rule needs a fixture that asserts **the rule it claims to test**, and every rule needs a **passing** case: a gate that can fail but also fails on a legal artifact is not stricter, it is wrong. `PASSING_CASES` and `PASSING_RECORDS` are those cases, and `KNOWN_GOOD_CITATIONS` are six sound citations that must still verify — a false-positive guard over the tree's own citations, not a corpus measurement.
- **The lens brief carries each new mechanism's purpose.** The author cannot check whether a mechanism answers its purpose, because answering a weaker question than the one stated is invisible from inside: the author knows which question was answered and believes it was the one asked. Six rounds have each found the previous fix's defect, and the lens is the only thing that has ever found anything. The brief therefore states, for each new mechanism, the proposition it establishes and asks whether the mechanism establishes **that** or a weaker question that is easier to check.

**What the sixth lens found in these five rules, and what it cost.** The lens read the change these rules made and returned FAIL — three Substantive findings, two of them in the mechanism itself:

- **A rule was claimed and only half enforced.** The qualifier sweep's site set was required to _equal_ the sweep's, and the code compared one direction only, so an extra entry escaped; a spelling difference between the two lists also made a legal record fail. The second list is gone — one sweep entry, one site string, one answer — and the brittleness went with it.
- **The coverage gate was not over every requirement.** It read the validator's source for required-field and enum checks, and a rule the scan could not see — a list that must be non-empty, an alternative a record may take instead — shipped with no fixture and no proposition, and the self-test stayed green while saying it covered every requirement. The set of requirements now includes the rules the source cannot show, and the two-direction check keeps the two lists in step.
- **The Drift rule did not reach the record's own surviving Drift filing.** The rule refused a class sweep entry filed as Drift in a document the record edits — and the record still filed §C9.2 as a Drift in an out-of-scope note and in a conflict note, saying it was _not edited here_, while its own sweep marked the site changed. The rule now covers the out-of-scope list too, and the record's stale notes are corrected.

**What the seventh lens found, and what it cost.** The lens read the change the sixth lens had demanded, and the same class of defect was in it again — in the mechanism, not the prose:

- **The coverage gate was per-_key_, not per-_rule_.** Two rules under one key inherited that key's single fixture, so the duplicate-case-id rule and the documents-must-be-a-list rule were enforced and untested, and a rule added under an existing key was invisible to the gate. The gate's unit is now the **rule**, identified by the message it produces: the validator's own source is parsed, every message it can report is extracted, and every one of them must be produced by some fixture. The gate found seven such rules in one run.
- **The fixture table had seven duplicate keys.** The later definition silently overrode the earlier, so the seven shadowed fixtures never ran and the self-test reported coverage it did not have. The table declared 68 fixtures and ran 61 of them; merging the duplicates restored the seven shadowed ones, and the same commit added eleven more, taking the running count from 61 to 79 — the gate had been counting entries, not rules. The table has grown since, and the self-test reports its own count. (An earlier draft of this sentence said "half the fixtures never ran"; the measured figure is seven of sixty-eight, about a tenth, and the sentence is corrected here rather than carried forward.)
- **The out-of-scope rule was one-directional.** A record could decline to edit a place its own sweep marks changed by naming that place more fully. The comparison now runs both ways, because the rule is about the place, not about which string is longer.
- **The RFC had a hole the batch opened.** §C9.2.1 permits a chain-level extension-id policy, and no validation rule said whether the amendment lands: §C1.2's table had no row for a chain policy that is not a canonical id, and the chain's floor is compared against it. Two implementations could land different outcomes on the same params. §C1.2 now refuses it with `ChainPolicyNotCanonical` — the rule RFC-0984 §R5 says belongs at `ChainParams` validation rather than at a per-write comparison — and §C6.1's unknown-strength row is scoped to the regimes in which a mission chooses, because under `ChainFixed` a mission restates the chain's policy and §C6.4's mismatch refusal covers it.

**The six patterns the reviews produced, and where each one is now
enforced.** These are not findings about one batch; they are the shape every
batch took, and they are why the protocol looks the way it does. The
propositions the record-level requirements establish live in `RULES`, in the
code. This section states the patterns and names the mechanism each one is
enforced by; where a pattern has no mechanism, it says so, because a sentence
about a mechanism is a claim and not evidence for it.

1. **A proposition about a mechanism is a claim, not an observation.** Only the mechanism establishes it. Every Substantive finding in the last three rounds was of this class: the sentence said "every rule", "must equal", "cannot hide here", and the code established a weaker relation. The consequences are mechanical: the propositions the record-level requirements establish live in `RULES`, and the sentences below name the mechanism a pattern is enforced by rather than restate a rule the code already states.
2. **The gate's unit must match the claim's unit.** "Every rule needs a fixture" requires the gate to be over rules, and a key is not a rule — two rules under one key shared one fixture, and a rule added under an existing key was invisible. The gate's unit is now the rule, identified by the static text of the message it produces, and every problem the validator reports about a record must be produced by some fixture. The gate does not see the self-test's own messages — the ones about the fixture table itself — and two rules whose messages read alike still share a fixture; both limits are stated below.
3. **A relation checked in one direction is half a relation — and a second side that can disagree is worse than a one-way check.** The three relations of this kind were fixed three different ways, and each way is the right one for that relation. The out-of-scope place is now compared in both prefix directions. The qualifier site set was **deleted** rather than made equal, because a second list of site strings that has to agree with the sweep's list is itself a defect: one sweep entry now carries the site, the rule it restates and whether the qualifiers are present. The Drift refusal is a **one-way membership test** and is not claimed to be a relation: a Drift filed in a document the record edits is refused, and a Drift in a document the record does not edit is the legitimate filing. What the pattern requires is that the sentence say which relation the code has.
4. **A witness that can silently not-run is not a witness.** The fixture table was a dict literal, and Python's dict semantics let the later definition of a key override the earlier one — seven times, so seven of the sixty-eight declared fixtures never ran and the self-test reported coverage it did not have. Nothing noticed, because the thing that would have noticed is the table itself. The self-test now compares the table **as it stands** against a shape written down beside it — for every group, how many fixtures it holds and a digest of what each of those fixtures **claims**: its label _and_ the rule it expects to be rejected by — and refuses any difference, naming it. The digest covers the asserted rule and not only the name because a shadowed definition can carry the same labels as the definition that shadows it; covering the rule is what lets the comparison tell the two apart. The comparison is at run time and not over the source text, because an earlier version of this check read the table out of the source and modelled Python's semantics to do it, and every version of that model was wrong about some shape in both directions: an alias, a rebound helper, a function-local name, a keyword or starred hand-off, a default argument, a container, an attribute target, an import alias, a match capture, a star import, `globals()` and `exec` under another spelling, a mutating method. Modelling a language is a much larger job than checking one table, and a check that is wrong in the passing direction is worse than no check. The shape is a **list of triples and not a mapping**, so a duplicate entry cannot shadow another there either — the defect class cannot hide in the instrument that looks for it. The comparison has its own witness: five mutated copies of the table — a group with its fixtures removed, a group holding another group's fixtures, a group the shape does not name, a group the shape names and the table does not hold, and a group whose fixtures assert other rules under the same labels — and each must produce a difference, or the self-test fails. The one shape it does **not** see is a group the source defines twice where both definitions carry the same labels _and_ assert the same rules: the table then looks exactly as written down, and the body that never runs is not in the digest. The self-test checks that this is still the case, so the limit cannot drift silently, and it is written down below.
5. **A permission is not a landing rule.** Narrowing a rule's scope leaves every site that states it without the scope asserting more than the rule now permits, and the record must say what each such site does now. In a mechanism record, a sweep site whose answer is `no` must carry that note, and a site that answers `n/a` — which states no rule — must say so too; both are refused when the note is empty. The rule is stated against the answer, not against the wording of the rule, so it reaches every site that answers either way and a note may simply record that the site states no rule. What the note says is the reader's job: the rule checks that the outcome is stated, not that it is true, and that limit is in `KNOWN_LIMITS`. This is the same shape as BLUEPRINT's rule about a requirement with no carrier: removing a rule's applicability is not specifying what applies in the case it no longer covers.

6. **A claim is a set and the evidence is an enumeration, so a claim that says every, all, none or each needs a closed universe, a re-runnable derivation, and a witness that reaches the branch it claims.** The members that were never enumerated are exactly the ones nobody looks for, and the reader of the record cannot see the gap from inside it — the record looks complete because it says what it says. So the universe is stated, the derivation is stated, and every member is named by a swept site, which is the one part of it a validator can check. **This is not a lexical rule.** A gate that triggers on the word "every" is the listed failure mode — it rejects a document for its wording and passes a false claim that uses a synonym. The universal claim is a question for the lens brief: does the universe cover the population the claim ranges over, and does the derivation, run again, yield the same set? The mechanical part is the member coverage, and it does not read the claim's wording. The layers rule is the same pattern one level down: a rule that binds a kind of implementation binds each implementation, so the record names either the mechanism they share or each implementation.

**Stop growing the author side.** Every field added in the last three rounds was
checked by the author of the record, and every one of them turned out weaker
than the proposition it stated. The two instruments that work are not
author-side: the lens brief, which asks whether a mechanism establishes its
proposition or a weaker one, and the coverage gate, which compares the
validator's own source against its own fixtures. A new field that the author
fills in cannot substitute for either.

**The rules added after the DCS batch, and why.** The DCS batch was the first
fix record written under this protocol, and four independent lens rounds over
it found six Substantive defects in a record that passed the validator at
every step. The recurrence analysis named four roots. Three of them are now
fields, and the fourth is a pattern the lens asks about rather than a rule the
validator can enforce.

- **`closure` exists because a claim that says every is a claim about a set, and the evidence for it is an enumeration.** The six findings came from three populations that were never enumerated: every decoder of a struct body, every dispatcher that checks a field identifier, and every layer that carries its own copy of the rule. One sentence of the RFC — "every decoder of a struct body" — produced three of the six. A record now states the closed set it ranges over (`universe`), the derivation that produced the members (`derivation`), what that derivation yielded (`result`), and the members themselves (`members`). The mechanical consequence is the point: **every member must be named by a swept site**, so a member the sweep never reached cannot be claimed. That is the direction the rule runs, and it is not the direction the defect runs: a record whose enumeration is _shorter_ than the population it claims — one decoder where the claim says every decoder — passes the gate, because the validator cannot read the claim. The completeness of the enumeration is the lens's question, and the derivation is not re-run by the validator either. These limits are written down.
- **`closure.layers` exists because a rule that binds a kind of implementation binds each implementation, and the implementations need not share a mechanism.** The decoder finding was exactly this: the built-in decoder and the hand-written revocation parser both decode struct bodies and share no code. Each layer therefore names either the mechanism every implementation of that kind goes through (`shared_mechanism`) or each implementation individually (`implementations`, each of which must be a member of the closure). A layer naming neither is refused — the layer is not bound — and a layer naming both is refused, because one of the two is the claim and naming both hides which.
- **`falsification` exists because a test that passes does not say the check is what makes it hold.** Three of the six findings were witnesses that never reached their branch: the test passed with the check deleted. Each refusal the mechanism adds now carries the case whose branch the witness reaches (`case`), the check performed (`check`), the observation that shows the witness reaches that branch (`witness`), and what happened when the check was deleted (`outcome`). A falsification naming a case the record does not declare is refused: a witness that reaches no stated branch witnesses nothing.

**What these rules do not check, stated plainly.** The `closure`'s `derivation` is checked for being present and not empty; the validator does not re-run it, so a derivation that names no search passes the gate, and only the lens can see it. A member is covered when its text appears in the name of a swept site — a substring match — and the rule does not judge whether that site really covers the member. A layer's `shared_mechanism` is checked for being named, not for naming a mechanism that exists, so a layer that binds nothing passes the check. The enumeration's completeness is not checked at all: the rule runs from the members to the sweep and not from the population to the members, so an enumeration shorter than the claim passes. These four limits are in `KNOWN_LIMITS`, so the boundary cannot drift silently, and the self-test fails if a documented limit stops being a limit. The same boundary applies to `falsification`: the `outcome` is checked for being stated, not for being true, and re-running the deletion is the lens's work. `purpose`, `scope`, `class` and `qualifiers_present` are checked for being present and not empty; **whether the stated proposition is the right one, and whether the answer is true, is the reader's job** — the same boundary `finding`, `method` and `counterexample` have always had. The validator cannot read the RFCs, so a record that answers `yes` where the site does not carry the qualifiers passes the gate, and a note that is present but says nothing — a dash, a word — passes the rule that requires one, while a note that is empty or only whitespace is refused. That is the honest limit of this round, and it is the lens's question to ask, not the gate's. The rule-level coverage gate identifies a rule by the static text of the message it produces, so two rules whose messages read the same are covered by one fixture, and a rule whose message shares its static text with another's is not told apart. The gate does not see the self-test's own messages — the ones about the fixture table — because it counts the problems the validator reports about a record. The check on the fixture table compares the table **as it stands** against a shape written down beside it, so it sees the table the interpreter builds and not the source that built it: a table assembled by any route is compared like any other, and one whose group was emptied, replaced or added to is a difference the self-test names, as is one whose group was shadowed unless the two definitions carry the same labels and assert the same rules. What it cannot see is that last case — the table then looks exactly as written down, and the body that never runs is not in the digest — and it cannot see a table that is _changed after_ the comparison runs. The shape is a written-down claim — a fixture added without the shape being updated fails the self-test and names the group, which is the intended direction, but the shape itself is asserted by the author and is not derived from the table. These are the gate's blind spots, and they are written down here so they are not rediscovered as defects.

**Run one independent lens over a fix batch before committing it, not after.** Every defect in a record that had passed came from a reader asking a different question than the author; no single question found them all, and the author's own question found none. The lens is a `verifier` with a brief that states a clean result is valid, that manufacturing a finding corrupts the signal, and that lists what is already known and backlogged so it is not re-derived.

**The brief must separate two lists that look alike and are not.** "Already known and backlogged" stops the lens re-deriving settled findings. "Questions previous lenses already asked" stops it re-running the same question — and a question no lens has asked yet is the only thing that has moved the defect count. A brief whose questions all come from defects the author has already seen points the lens at classes the author already knows. Name at least one question no earlier lens asked.

**`kind: editorial`** needs only `sweep` and `divergence`. A wording or derived-text correction must not pay for mechanism checks; the test is whether the change alters what someone must build or must refuse.

**What this does not do.** It cannot verify that a resolution is correct, only that one was written, and it does not catch a design that is wrong rather than under-specified. Its guarantee is that the enumeration exists and is auditable in a minute — which is the step that was skipped when two CRITICAL findings on the same field were found in consecutive rounds. The strengthened fields raise the cost of an un-derived enumeration; they do not make the validator a judge of the fix. That is what the pre-commit lens is for.

## The Tree Is Pre-Production — No Backwards Compatibility

**There is nothing in production, nothing in a testnet, and no data to be compatible
with.** No DID has been generated, no DID has been stored, and no artifact in the tree
holds an identity that a deployment depends on. The tree is in constant development,
and nothing is owed a compatibility guarantee.

**What this means for every RFC and every mission:**

- **Break cleanly.** A wire shape changes and the old shape is **deleted in the same
  change**. The tree's precedent is the capability bundle's V2 envelope: V2 was
  introduced and V1 was deleted together, with no window and no dual-write period.
- **Do not specify a window.** No compatibility window, no dual-write period, no
  dated retirement, no rollback analysis — for a fleet that does not exist. Those are
  the right answers to a deployment question; answering it before the deployment
  exists buys nothing and shapes the design around a problem the tree does not have.
- **Keep the wire discipline.** A payload kind identifies a message type. When a
  deployment exists and a shape must change under a fleet, the shape change gets a
  **new kind id** — the kind is the version — and the rollout is chosen then, by the
  RFC that introduces it.
- **Forward-engineer instead.** When a design has to work in the production scenario,
  write down **what the mechanism will be, what it will cost, and what would have to
  be true for it to be safe** — as guidance, not as an obligation. This period is the
  exercise: the production scenario should be a solved problem when it arrives, and
  the design should not preclude it.

**Terminology: there is no "production code" in this tree.** Do not describe
anything here as "production code", "the production path", or "in production".
The tree is pre-production, so the phrase names something that does not exist,
and it quietly implies a deployment whose absence the rest of this section depends
on. Say **pre-production**, or name what you actually mean.

Two senses are easy to confuse, and only one of them is an error:

- **Calling this tree's code production code — an error.** "No production code
  installs a snapshot" should be "no code outside tests installs a snapshot". The
  second is a fact about the tree; the first implies a fleet.
- **Contrasting shipped code with test code — say what you mean.** "Has no
  production implementation" is usually reaching for "nothing outside
  `#[cfg(test)]` implements it". Write that. Do **not** mechanically rewrite it
  to "no pre-production implementation", which says nothing: everything here is
  pre-production.

**"The production scenario" stays, and keeps its meaning** — the deployment that
does not exist yet, which forward-engineering is written against. It is a design
target, not a description of this tree, and the two are not the same claim.

The house rule is `docs/BLUEPRINT.md` §Compatibility and §Consistency Checklist
("Clean breaks"). RFC-0975's round-2 compatibility window was **withdrawn** under it
— see that RFC's v0.4 version history row.

## Development Workflow

### Shell Command Guidelines

**DO NOT use compound shell commands** (e.g., `cd path && command`). Instead:

- Use separate Bash calls sequentially when commands depend on each other
- Use absolute paths to avoid needing `cd`
- If cd is absolutely necessary, use separate tool calls

### Searching gitignored paths — `glob` and `grep` under-report

**`glob` and `grep` exclude gitignored paths by default.** `/docs/plans/` and
`/docs/reviews/` are gitignored scratchpads, so a search over them returns
nothing and reads as "the directory is gone". It is not. Use `ls` or `find`
directly to establish whether a gitignored path exists, and use `grep` with an
explicit narrow `path` when you need its contents.

Two failure modes this caused, both avoidable:

- A `glob` for `docs/reviews/*.md` returned no matches, which was read as the
  directory having been deleted. It existed, with nine subdirectories and a
  44 KB deliverable, and the audit it contained was needlessly re-derived from
  scratch. `git check-ignore -v <path>` tells you whether a path is the reason
  a search came back empty.
- `ls -la dirA/ dirB/ | head -30` listed only the first directory, and the
  absence of the second was read as absence on disk. Do not pipe a
  multi-directory listing through `head`; list one directory per call.

**Never conclude a path is missing from an empty search result without first
checking whether the search was scoped to exclude it.** An empty result is
evidence about the query, not about the filesystem.

### Rust Development Commands

**Lint (must pass with zero warnings)**

```bash
cargo clippy --all-targets --all-features -- -D warnings
```

**Format**

```bash
cargo fmt
```

### Documentation

The `/docs` tree is already in the repository. There is **no** scaffolding
script: an earlier version of this file documented `scripts/init-docs.sh`,
which has never existed in this history. New documents go in the numbered
directory for their topic, and the conventions that govern them — naming,
required sections, decomposition thresholds, deferral rules — live in
`docs/BLUEPRINT.md`.

## Repository Conventions

- Marine life emoji theme: 🐙 (assistant), 🦑 (execution), 🪼 (network)
- Project tagline: "Private intelligence, everywhere"
- Philosophy: AI should be private by default, distributed by design, sovereign by choice

### Crate dependency rationale

Every `Cargo.toml` dependency entry that is non-trivial should carry a comment explaining **why it's there** (which layer, which RFC mandates it, which substrate). This is what makes the layer model auditable; without rationale comments, dependency direction decays over time. Example:

```toml
# Wallet signing substrate (Layer B years-stable; RFC-0009 §Identity)
ed25519-dalek = { version = "2.2", features = ["serde", "zeroize"] }
```

(The example label uses "Layer B years-stable" — see the crate stability table above for the column this maps to.)

For RFC / mission / specialized-node checklists (mandatory sections, naming conventions, decomposition thresholds, deferral rules, etc.) — see `docs/BLUEPRINT.md` §Mission Lifecycle and §Consistency Checklist. CLAUDE.md captures the principles; BLUEPRINT.md is the operational playbook.

## Branch Strategy

CipherOcto uses **Trunk-Based + Feature Streams**:

| Branch       | Purpose              | Protection                       |
| ------------ | -------------------- | -------------------------------- |
| `main`       | Always releasable    | PR only, all checks, 1+ approval |
| `next`       | Integration lane     | CI required, direct push OK      |
| `feat/*`     | Contributor features | CI required                      |
| `agent/*`    | AI-generated work    | CI required + extra review       |
| `research/*` | Experimental         | CI required                      |
| `hotfix/*`   | Emergency fixes      | PR to main                       |

**Golden Rule:** Nobody pushes directly to `main`. Push + remote writes (`gh pr/issue/release`) require explicit user instruction per `docs/05-process/engineering-rules.md` §Git workflow + `docs/05-process/engineering-rules.md` §Git workflow.

## RFC Reference Conventions (Reaffirmed)

When referencing RFCs in prose, cross-references, changelogs, and approval criteria — use only the number. Never include status, version pins, or metadata. Example: `RFC-0909` not `RFC-0903 (Accepted v63)`. **Why:** Status/version in references causes sync bugs and verbose noise. Only the RFC's own Status header and version history table carry version info. See **§Architectural Principles** for the broader referencing discipline (no central enums for extension-bearing types; section refs not line refs).

Full documentation: `.github/BRANCH_STRATEGY.md`
Branch protection rules: `.github/branch-protection-rules.md`

## Documentation Standards

**Diagrams:** Always prefer Mermaid diagrams over ASCII art. Mermaid is:

- Rendered in GitHub, VS Code, and most Markdown viewers
- Easier to maintain and edit
- Consistent with modern documentation practices

**Example:**

```mermaid
graph TD
    A[Start] --> B{Decision}
    B -->|Yes| C[Action 1]
    B -->|No| D[Action 2]
```

**When creating or updating docs:**

- Use `mermaid` code blocks for flowcharts, state diagrams, sequence diagrams
- Avoid ASCII art (`┌─`, `└─`, `─►`, etc.)
- If existing ASCII diagrams exist, convert them to Mermaid

**Markdown Formatting:**

- All markdown files must pass Prettier formatting
- Run `npx prettier --write <file>.md` before committing
- Ensure files end with a newline
- Use consistent heading hierarchy (no skipping levels)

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

| Field                       | What it forces                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `acceptance`                | a property of the mechanism, stated **before** editing — not "the finding's site reads correctly"                                                                                                                                                                                                                                                                                                                                                                                                |
| `acceptance_test`           | **how that property was tested**, not restated. A property nobody tested is an assertion                                                                                                                                                                                                                                                                                                                                                                                                         |
| `cases`                     | the value space: every case the mechanism must handle (first, normal, boundary, absent, refusal)                                                                                                                                                                                                                                                                                                                                                                                                 |
| `closure`                   | the closed set the claim ranges over, the derivation that produced its members, what that derivation yielded, and the members themselves — **every member named by a swept site**                                                                                                                                                                                                                                                                                                                |
| `closure.layers`            | each kind of implementation the rule binds, naming either the mechanism all its implementations share (`shared_mechanism`) or each implementation individually (`implementations`)                                                                                                                                                                                                                                                                                                               |
| `closure.count`             | the size of the member list beside it. The prose count is the lens's question, because only the lens can re-run the derivation; the number beside the list is the list's own size, and "eighteen places" above a list of seventeen is a count the document does not bear out                                                                                                                                                                                                                     |
| `claims[].document_quote`   | the sentence in the claim's **own** document that makes the claim. The source a claim rests on is the external document its `authority` names; without the document's own sentence a claim can be filed against a document that never says it — which is how the protocol batch's own lens found a claim about the tree filed against the RFC that corrected it. The quote is read back from that document by `verify-quotes`, not by the record check, and that is one of the documented limits |
| `claims`                    | the substantive claims the **changed documents** make about the tree and the corpus, each with the document it is about, the source it rests on, the quoted sentence, and how it was measured. A record backs a mechanism; the documents it lands in also assert things, and those assertions were unbacked until the DID batch's second lens found three of them false                                                                                                                          |
| `closure.derivation_output` | the places the stated derivation yielded. The members are the subset of those the claim ranges over, and the output is what the search produced, so the lens can diff the population against the members without re-running the search itself, and a member the output does not hold was not derived by the derivation the record states                                                                                                                                                         |
| `class_sweep[].disposition` | what the batch did about each finding: `superseded` (the batch's own amendment replaces it), `residual` (it stands, and the record says where that is stated), `out_of_scope` (it is out of scope, and the record says so), or `not_an_instance` (nothing was found, and the entry says why). A finding the record does not reconcile is refused                                                                                                                                                 |
| `falsification`             | each refusal the mechanism adds: the case whose branch the witness reaches, the check, the witness, and what happened when the check was deleted                                                                                                                                                                                                                                                                                                                                                 |
| `symbols`                   | every symbol in every rule resolved to bytes / a value / a source / a decision, with an authority                                                                                                                                                                                                                                                                                                                                                                                                |
| `defect_class`              | what **kind** of defect this was, named as a class rather than as this instance                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `class_sweep`               | where else that **class** lives in the document, each with its own `method` and `finding`                                                                                                                                                                                                                                                                                                                                                                                                        |
| `surface_added`             | every normative surface the edit **creates or widens**, each attacked against the post-edit text                                                                                                                                                                                                                                                                                                                                                                                                 |
| `sweep_method`              | how the sweep was **derived**. Grepping for the phrasing just written cannot find the claim in other words                                                                                                                                                                                                                                                                                                                                                                                       |
| `objects_touched`           | the objects the edit touches; each must be covered by a sweep site, whatever claim that site makes                                                                                                                                                                                                                                                                                                                                                                                               |
| `sweep`                     | every site asserting **or consuming** the claim, each with its own `object`, `method` and a reason when unchanged                                                                                                                                                                                                                                                                                                                                                                                |
| `conflicts_checked`         | every other rule constraining the same object; an `incompatible` verdict fails the record                                                                                                                                                                                                                                                                                                                                                                                                        |
| `divergence`                | could two implementations holding identical inputs reach different outcomes? `yes`/`unknown` fails                                                                                                                                                                                                                                                                                                                                                                                               |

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
- **The coverage gate is over rules, not keys.** `RULES` names, for every requirement the validator enforces, the proposition it establishes — so the propositions live in the code and this document does not restate them. The gate fails when a requirement states no proposition and when a proposition names no requirement — both directions, because either one silently narrows what the gate can see. Every rule needs a fixture that asserts **the rule it claims to test**, and the gate needs legal records that no rule misfires on: a gate that can fail but also fails on a legal artifact is not stricter, it is wrong. `PASSING_CASES` and `PASSING_RECORDS` are those legal records, one per case rather than one per rule, and `KNOWN_GOOD_CITATIONS` are six sound citations that must still verify — a false-positive guard over the tree's own citations, not a corpus measurement.
- **The lens brief asks for the numbers to be re-derived and the searches to be re-run.** A measured value and an enumerated population are the two things an author cannot check from inside: the author wrote the value and believes it, and the author wrote the list and believes it is the population. Both were wrong in the same batch — a measured value that was not a byte string, and a census that named six places where the record's own list named fifty. **The protocol checks that a measurement is stated and not that it reproduces, and that a member list is the size it says and not that it covers the population**; re-deriving the value and re-running the search are the lens's work, and the brief has to ask for them by name, because a brief that asks whether the prose reads well will not find a value that is 65 characters long. The lens is the only instrument that has ever found anything, and a measurement nobody re-derives is an assertion wearing a number's clothes.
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

**The ten patterns the reviews produced, and where each one is now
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

7. **A restatement inherits its source's scope, so a claim that says more than the document it cites is a new claim and needs its own evidence.** The DID batch restated RFC-0873's "a 32-byte base58btc payload is 42–44 characters depending on the value's leading bytes" as a law, and the corpus held a second, superseded statement of the same fact in RFC-0872 ("43–44"). The quote was verbatim and the claim built on it was broader than the quote. Verbatim-ness is not scope: the validator reads the sentence back, and only the lens can read how far the new claim reaches. The mechanism is `claims`, which requires every claim to name its source, and the lens's question, which the record must be written to answer.
8. **A claim and its own sweep are two views of one population, so a sweep that finds an exception inside the population the claim ranges over makes the claim wrong until it is scoped or the exception is named.** The DID batch's record named a registry check that accepts a hash field carrying the key itself — the exact reading the batch's document superseded — while the document claimed the whole tree conforms. The record knew and the document did not, and nothing reconciled them. The mechanism is `class_sweep[].disposition`, which requires every finding to say what the batch did with it and refuses a finding the record does not reconcile.
9. **A derivation that writes its members down is an answer with the question attached, and an answer nobody can diff is a claim.** The DID batch's record stated its derivation as a prose walk that listed the six tree sites it had found, so a reader could not re-run it and see whether the walk was complete; and the protocol batch's record stated seven places it had found, over a population that has since grown to thirteen, so the population and the members could not be compared at all. The mechanism is `closure.derivation`, which refuses a derivation that names a member, together with `closure.derivation_output`, which carries the places the search yielded so the lens can diff the population against the members.
10. **A rule that ships with no fixture able to catch its removal is a rule that is not there.** The protocol batch's first lens round found a rule — that a claim names its source — enforced in the validator and covered by a fixture that another rule also satisfied, so removing it left the self-test green and nothing tested it. The mechanism is the self-test's mutation gate: every check the validator makes is switched off in turn and the fixtures have to notice, and the gate found two such checks on its first run.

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

**The rules added after the DID batch, and why.** The DID wire form batch was the first batch whose RFC was _new_ rather than an amendment to a tree that already said the right thing, and its second lens round found six Substantive findings in a batch whose every gate was green. Three of them had the same shape as the ones before, and three were new shapes the protocol had no word for.

- **`closure.count` exists because a count stated beside a list is checkable and a count stated in prose is not.** The record said "Eighteen places" above a list of seventeen members, and said "nine were found" beside a walk that found thirteen. The number beside the list is the list's own size, so the validator compares them; the number in the prose is the lens's question. This is the same lesson as the closure rule itself, one level down: **the field makes the claim legible, and only the lens can judge whether the claim is true.** A rule that checks a number against a list catches the number, and it cannot catch the enumeration.
- **`claims` exists because a record backs a mechanism and the documents it lands in also assert things.** The three false claims the DID lens found were all in the RFC's prose and none of them in the record: a payload's length range, a whole-tree conformance claim, and a statement that no implementation emitted a form the tree emits. A record that only enumerates the mechanism cannot see them. Each claim now names the document it is about, the source it rests on, the quoted sentence and how it was measured, and the quote is read back from the file the authority names, like a symbol's quote. **Whether a claim says more than its source says is still the lens's question**, and the limit is written down.
- **`class_sweep[].disposition` exists because a sweep that finds an instance and says nothing about it is a finding parked.** The DID batch's record named the registry check and left it there, and the document the same batch landed claimed the whole tree conforms. A finding now states what the batch did with it, and a finding the record does not reconcile — swept, conflicted, or declared out of scope — is refused. A `not_an_instance` finding must say why, so "nothing was found" is an answer the record has to give rather than assume.

**The rules added after the protocol batch, and why.** The protocol batch changed the validator rather than a document, and its own first lens round found a defect the previous rounds' shape had produced again: a rule was enforced, and a fixture exercised it, and removing the rule changed nothing the self-test could see. The rules below come from the same question — _what does the instrument actually see?_ — asked of the coverage gate, of the closure's derivation, of a claim's document, and of a gate that replaced another gate.

- **The coverage gate is a mutation gate.** The gate used to ask whether some fixture **produces** a rule's message. A rule that fires alongside another rule is produced by that other rule's fixture, so the gate was satisfied while nothing tested the first one, and a rule could be removed without the self-test noticing. The gate now asks the other question: every check the validator makes is switched off in turn, and the fixtures have to notice. The unit of the mutation is the **rule**, and the switch-off removes that rule's own messages from the problems each fixture is rejected by — the ones its own template recognizes — so a rule that another rule's message has taken over is still seen, and two rules that share their opening words do not take each other's messages with them. The switch-off is **message-local**: it removes the messages the rule produced and does not re-run the code path that produced them, so what it measures is whether the fixture that names the rule loses its expected text and not what a later rule would have reported. The requirement level is switched off the same way, but its unit is the **call site** that requires the key and not the key: the messages that call site produced are removed and the checks that read the key are left alone, so what is measured is that call site's own check. A key that two call sites require is two units, and switching one of them off leaves the other's messages in place, which is what tells the two apart. The gate's own witness is a fixture table with the fixtures that assert one rule removed, which the gate must then report. On its first run the gate found four checks no fixture covered: the requirement that a MUST surface names what its party holds, the requirement that an out-of-scope note names its site, the requirement that a surface's kind is one of the enum, and the refusal of a conflict the record calls incompatible.
- **The mutation gate has a witness of its own, and its refusal is the ambiguous fixture.** Switching a rule off removes that rule's own messages, so the fixture that names the rule loses its expected text — which is what proves the fixture tests that rule. A fixture whose expected text is carried by **two** rules' messages does not lose it, and the rule it names cannot be told apart from the other one by that fixture: the switch-off changes nothing about what the fixture is rejected by. That is the shape the gate refuses, and it is the only shape it can refuse, so the self-test builds it: over a battery where every fixture names one rule the gate has nothing to refuse, and **a gate with nothing to refuse is not a gate**. The witness is a row the self-test constructs — two rules' messages that share a text — and the gate must report it. The refusal names what was measured: not that the rule still produces its message, but that the fixture's expected text survives the switch-off because another rule's message carries it too.
- **A rule is attributed to the fixture that names its message.** The earlier gate asked whether some fixture produces a rule's message, and any change in a fixture's problems counted as that fixture noticing — so a rule that fires _beside_ another rule was credited with the fixture that exercised the other one, and the rule could be deleted with the self-test still green. That was measured: a rule added next to the sweep rule, with a message of its own, was reported as covered, and deleting it changed nothing. The rule's identity is therefore its **message template** — the literal text of its message with the record's own values as placeholders — and a fixture asserts the rule that **owns** the message its expected text names. The most specific template that matches owns the message; two templates that match equally well own it between them and the message is left unowned rather than guessed at, and an unowned message is never the evidence that a rule is covered. Every rule must be asserted by a fixture that names it, and switching a rule off must remove that rule's own messages and no other rule's: the switch-off filters the messages the rule owns, so two rules that share their opening words do not take each other's messages with them. The requirement level is switched off too, and its unit is the **call site** the validator makes — the place in its own source where a key is required, named by the function, the key, the lines it is written on and the helper that makes it — and not the key and not the pair of function and key. Every call site is switched off in turn and the fixtures have to notice, so a call site nobody exercises is reported by the function, the key, the lines and the helper it is made at.
- **A requirement is attributed at the key, and its own gate refuses the shape the call-site gate cannot see.** The call-site gate asks whether a fixture noticed a call being switched off, and its unit is the call. A fixture whose expected text is carried by **two different requirements'** messages does not lose that text when either one is switched off, so the two requirements cannot be told apart by that fixture, and the call-site gate sees nothing. The requirement attribution gate is the one that refuses that shape: it switches the **key** off — every message that reports that key's presence goes away, the ones that say the key is missing, empty or whitespace only — and asks whether the fixture that named it still loses its expected text. The switch-off is at the key and not at the call site, because the shape it refuses is two requirements and not two calls; the gate still enumerates the call sites, so a key that two call sites require is reported once for each of them, and the rows it reports are rows and not requirements. The call-site gate's shape is a call that no fixture exercises, and the two gates refuse different things. Each has a witness in the self-test, and each is refused by the whole command rather than by a helper.
- **A gate's unit must be the unit its own text names, and every gate must be witnessed by the command that runs it.** The requirement level of the coverage gate said it refused "a requirement the validator enforces that no fixture exercises" and read the **key**, while the mutation gate's own text said the unit of the mutation is the **call**. Two units in one gate: a new call under a key another call already enforced shipped with nothing testing it, and the gate stayed green. And each of the four gates' refusals could be deleted with the self-test still green, because the witness called the gate's helper and never the command that runs it. So two rules, both from the same round: **the unit a gate enforces is the unit its text names**, and **a gate is witnessed by the whole command refusing a shape that gate exists for** — a witness that calls the helper proves the helper and not the gate.
- **A gate that replaces another gate must be measured against the mutation the gate it replaced caught.** The requirement level of the coverage gate had been replaced by a **presence check** — a requirement counted as covered when a fixture _group_ was named after its key — and the replacement was read as an improvement. It was not: the presence check does not notice the mutation the gate it replaced caught, which is a requirement enforced under a key no fixture exercises, with a fixture group named after that key whose fixture exercises another rule. That mutation passed the replacement and was refused by the gate it replaced, and the requirement was there and nothing tested it. **A replacement is not a fix until it has been measured against the shape the thing it replaced refused**, and the measurement is a mutation, not a reading. The requirement level now switches each call site off in turn and watches the fixture battery, so the mutation is refused by name, and the gate has a witness of its own: the fixtures that exercise one call site are dropped, and the gate has to report that call site.
- **A switch-off must change one thing and name it, or it measures a difference it does not claim to measure.** The requirement level switched a call off by **skipping** it, so the call returned nothing where it had returned a value, the checks that read that value stopped running, and their messages vanished too. The gate then read the vanished messages as evidence that the fixture exercised the call that was switched off, and it credited a call with a message it never produced: a new check added where the value fed a later rule was reported as covered by the fixture that exercised the later rule, and the self-test stayed green. Two lessons, both from that round. **A switch-off is message-local and value-preserving**: the call still runs and still returns what it returned, so the checks that read its value keep reporting, and the only messages that go away are the ones the call itself produced. And **the unit is the call site, not the pair of function and key**: two calls in one function that require the same key are two calls, and a gate that reads the pair cannot tell them apart, so a second check under a key another check in the same function already enforced was invisible to it. The unit a gate names in its own text is the unit it must enforce down to the line.
- **A record that states a key twice is refused, because the check cannot see the earlier value.** A plain YAML parse keeps the **last** value of a duplicated key and the earlier one is gone, so a record can carry two counts and every check reads one of them and reports the record as complete. The loader therefore reads the record's own text for the keys a mapping states twice, and refuses the record when it finds one: **a record that cannot be read unambiguously cannot be checked**, and a check that passes it has not checked it. The self-test writes a record that states a key twice and requires the loader to refuse it, so the refusal is a gate and not a hope.
- **A number in a record's prose is a second copy of a number the fields already carry.** The fields are checked against the lists they describe — the count is the size of the member list, and the validator compares them — and a prose number is checked against nothing. It drifted three times in one batch: "six places" beside a list of fifty, "twenty-two locations" beside a count of thirty-two, and "two checks" beside a list of four, each of them a sentence an implementer would read and believe. **The prose says what the composition is and the numbers live in the fields.** Where a prose number is the point — a measurement, a census, a count of findings — it belongs in a claim with its measurement, and the lens re-derives it there; the prose around it says which claim it is.
- **Two rules may not share their message.** A fixture asserts one message, so two rules that produce the same message cannot both be tested, and the one that is not is the one that can be lost without anyone noticing. The rules' messages are therefore made distinct — the type checks that all said "must be a mapping" now say what they are a mapping of — and a rule that would share another's message is refused by the alias rule, which has a witness of its own.
- **`closure.derivation_output` exists because a search's output is evidence and a member list is a claim about it.** The members are the subset of the places the search yielded that the claim ranges over. Carrying the whole output lets the lens diff the population against the members without re-running the search itself, and it makes the rule mechanical in one direction: **a member the output does not hold was not derived by the derivation the record states**, and is refused. The completeness of the output against the true population is still the lens's question, and it is written down as a limit.
- **`closure.derivation` refuses to name a member.** A derivation states the search, not the result: the token of a member — the text after its location — must not appear in the derivation's text. A derivation that already writes the members down is an answer with the question attached, and a reader cannot re-run a list that is in front of them.
- **`claims[].document_quote` exists because a claim filed against a document is a claim the document may not make.** The `authority` of a claim names the external source the claim rests on; the `document` names the document the claim is about. Without the document's own sentence, a claim can be filed against a document that never says it — the protocol batch's own lens found a claim about the tree filed against the RFC that corrected it. The sentence is read back from that document by `verify-quotes`, and the record check itself reads no file, which is one of the limits below. The quote must be a sentence of at least four words and twenty characters, like the authority quote it sits beside: a one-word quote matches every document. The read-back is a **function and not a block inside the verifier**, so that the self-test can exercise it — a rule that only ever runs inside a loop has no witness, and a witness is the only way to know that deleting the loop would be noticed.

**The rules added after the round-nine DID round, and why.** The round-nine lens found the same shape three times in one batch, and the shape is the shape of every prose number that has ever drifted: the record stated, in prose, a partition of a population that its own lists contradicted. The acceptance named two sites as amended where the amendment itself named nine; the closure's result said one of nine sites stated the other reading where three did, and listed three documents as stating it where six did; and the sweep entry for a document's section asserted a sentence that lives in a different section of the same document, so the sweep passed over the finding that section held. None of these was a wrong enumeration. Each was a partition written twice — once as a list the validator can check, once as a sentence nothing checks — and the two copies had drifted apart.

- **A partition stated in prose is a second copy of the enumeration, and it drifts like one.** A record that divides a population — amended against conflicted, the other reading against the elected one — states the division twice: as the members and the dispositions that carry it, and as the sentence in the acceptance or the closure's result that tells the reader which member is in which part. The sentence is the copy that is checked against nothing. So the two rules follow from the same place as the rule about prose numbers: **the partition lives in the lists, and the prose names the lists rather than restating them.** Every member of a closed set belongs to a part, and every part names all of its members — the DID batch's acceptance had nine amended sites in the record's own amendment and two in its prose, and the record's own class sweep agreed with the amendment and not with the prose. Where a part's membership cannot be read off a list, it is stated as a list.
- **A swept site's assertion is that site's own claim.** A sweep entry names a document and a section and then says what that site asserts, and the assertion is read by a reader who will go and look. When the assertion was taken from a different section of the same document — the election in a summary, attributed to a motivation section — the sweep recorded a claim the named site does not make and skipped the claim it does. **A site is a section, and the assertion attributed to it must be the sentence in that section.** A site whose section states the other reading is a finding, and it is disposed of in `class_sweep` like any other, which is the rule that already existed and was not applied because the sweep had attributed the wrong claim to it.

**The rules added after the round-eleven round, and why.** The eleventh round found the same shape in both batches at once: a record's own lists and its own prose about the same site disagreed, and a closure named a place that does nothing. The enumerations were not wrong. The classifications were written in more than one place, at different times, from different readings of one site — and two copies of a classification drift exactly as two copies of a number do.

- **One stated rule classifies a site, and every place that classifies one applies it.** A record that divides a population by what a site says must state the rule it applies — for the DID record, that a site names the key when something in the list, the vector or the struct it sits in identifies the 32 bytes as the public key's — and every place that classifies a site must apply that rule and not a fresh reading of it. The closure's result said the DID-format bullet names the raw key and the class sweep said the bullet names a value without saying what the value is, and each sentence looked right where it stood. **The rule that produced a classification lives in one place, and the places that apply it say so.**
- **A number inside a sentence is a number.** The rule about prose numbers applies to a count that sits inside a sentence and not only to a count beside a list: "Three of the eight name the raw-key payload outright" was followed, in the same sentence, by four names. A sentence that enumerates and counts is two copies of one claim, and the count is the copy that drifts. Where a sentence enumerates, the count is the size of the enumeration beside it, and the two are read together.
- **A closure names places that do something.** The protocol record's closure named a function with no caller: the batch had introduced it and never wired it, and the sweep asserted a behaviour that lived in a different function. A member of a closure is an enforcement point, and an enforcement point with no caller enforces nothing. **The closure is a claim about the tree, and reading the tree is the lens's question** — the validator cannot see that a member is dead.

**The rules added after the round-twelve round, and why.** The twelfth round found, in the DID batch, a statement that belonged to a section and was in neither of the two places that had to account for it: not in the record's classification of the section, and not in the reach of the amendment that supersedes it.

- **A section's notes are part of the section, and a classification and an amendment must reach the same unit.** RFC-0009's §Verification was classified by its step, which decodes a DID's suffix to 32 bytes without saying whose bytes they are, and RFC-0137's Amendment 3 superseded that step. The Note under the steps was in neither: it says the earlier draft's comparison of the parsed-DID bytes against `Identity.public_key` was redundant and implicit, and a comparison is redundant when the two are the same thing — so the note reads the identity form, and it survived the amendment. **Where a document's step and the note under it are two statements, they are two sites**, and a record that classifies the section and an amendment that supersedes the step must both reach the note, or the note states something no one accounted for.

**The rules added after the round-fourteen round, and why.** The fourteenth round found a correction that had landed in two places and not in the others: the key switch-off was described as removing every message that names the key, and it removes only the three that report the key's presence. The correction was written into the section of this document and into the docstring beside the code, and the record's own prose and its sweep assertions kept the wider wording — the class the batch exists to catch, inside the batch.

- **A correction to a mechanism's description reaches every place the mechanism is described.** A record states a mechanism in its acceptance, its claims, its closure's result, its falsifications and its sweep entries, and a document states it in prose and in a docstring. When one of them is corrected, the others keep the old wording unless they are corrected too, and the copy left behind is the one a reader is most likely to quote — a record that says the switch-off removes the messages that name the key, beside a docstring that says it removes the messages that report the key's presence, is two mechanisms in one tree. **The description is one thing, and it is written in as many places as it is stated.**

**The rules added after the round-fifteen round, and why.** The fifteenth round found a stated measurement that the tree does not produce: the record's falsification said the coverage gate reported three call sites, and two of the three reproduced exactly while the third did not — the call site it named was exercised by a fixture of its own.

- **A stated measurement is re-run before it is stated.** A falsification's outcome is the one field of a record that asserts what a machine printed, and a machine's output is checkable: the mutation is described, so the mutation can be run, and the rows the gate prints can be read. **A number in an outcome is a measurement, and a measurement is re-measured** — the two rows that reproduced were the whole finding, and the third was the author's expectation carried into the sentence.
- **The description of a mechanism lives beside the mechanism.** The narrow wording of the key switch-off was written into one docstring and into the record, while the two functions that implement the switch-off and the predicate kept the wider one, and CLAUDE.md then said the correction had reached "the docstring beside the code" — beside one of them. **Where a mechanism is implemented in more than one function, every function's own description states it**, because a reader opens the function they are reading.

**The rules added after the round-seventeen round, and why.** The seventeenth round found a scope stated wider than the mechanism it names: a record's case said "every required key the validator enforces", and the gate enumerates the keys the two helpers require, which is not every key — two of them are enforced by a message written by hand.

- **A scope names the population the instrument enumerates.** A gate that switches off the keys its own helpers require does not switch off a key a hand-written message enforces, and a record that says "every required key" claims a population the instrument cannot see. **The scope says what the instrument enumerates**, and what it does not enumerate is named beside it, so a reader knows which shape is refused where.

**The rules added after the round-eighteen round, and why.** The eighteenth round found an amendment that named the wrong document: RFC-0137's §Amendment 9 amends a CLI-side DID construction, and it attributed that construction to "RFC-0011-o", a number the corpus gives to two files.

- **An ambiguous number is cited by its path.** The corpus's numbers collide — twenty-four of them name more than one file, and by a bare four-digit prefix twenty-eight do — so a reference by number is a reference to a set. A document that amends another names it by its title and its path, and says why it does so when the number is one of the colliding ones. **The reader of an amendment lands on the section the amendment amends**, and the number in the corpus cannot promise that.

**The rules added after the round-twenty round, and why.** The twentieth round found a record that contradicted itself in one sentence: its acceptance said the carrier's genesis constant "differs with" the identity form, and its own falsification said "the two constants differ", but a passage in the derivation said "no constant changes with the form" — true of the construction the constant is computed under, false of the constant's value, and the passage did not say which of the two it meant.

- **A "nothing changes" sentence names the thing that does not change.** A derivation that says no constant changes with a form has to say which constant property is unchanged — the construction the constant is computed under, not its value. A subject that is a whole object when the claim is about one of its attributes is a claim about the wrong subject, and it contradicts the record's own acceptance.
- **A falsification exhibits the measurement it claims.** The falsification on the genesis constant said "the two constants differ" and showed neither constant, no preimage and no command, so the outcome asserted the branch instead of reaching it. **An outcome that names a measurement shows the measurement** — the two values, the construction that produced them, and the input each was computed from.

**The rules added after the round-twenty-one round, and why.** The twenty-first round found a correction that was applied to one site of a class and not to the others: the record's acceptance said the carrier's genesis constant "differs with" the identity form, and the derivation said so too, but a sweep note in the same record said "the edit changes no constant" — false of the constant's value, and true only of the construction the constant is computed under. The same round found a sweep site anchored to §C7.1.2 when the site it described is in §C7.1.1, and a third changed place in the same document with no sweep site at all, and a conformance sentence that pointed at a mission that does not exist.

- **A correction reaches every site that states the claim.** A sweep note that restates a claim is a second copy of it, and it is as wrong as the first copy when the first is fixed. **Every place that states the claim states it the corrected way**, and the sweep is where the places that state claims are enumerated — so a wrong copy is not a wording slip, it is a site the sweep reached and left behind.
- **A sweep site's anchor is the section the site is in.** An anchor that names a neighbouring section sends the reader to a section that does not hold the text, and a sweep that names the wrong section evidences nothing. **The anchor is read back from the document before it is written**, the way a quote is.
- **A changed place has a sweep site.** A document's edit changes named places, and every one of them is a site that asserts or consumes the claim. **The sweep enumerates the changed places**, so a change that no site covers is a change no reader can follow.
- **A reference names a document that exists.** A sentence that points at a mission, a crate or a file must name one that is in the tree; a reference to a document that does not exist is a reference the reader cannot follow, whatever the sentence means.

**The rules added after the round-twenty-two round, and why.** The twenty-second round found a sweep method that said it read "the eight amendments" when the document carries nine, and that checked "each against the section it supersedes" when one of the nine supersedes nothing — a stale number and a stale predicate in the very entry the previous round had rewritten.

- **An enumeration in a method names every member, and names how many it has.** A method that says it read a set states the set's size and its membership, and the two are one fact. A member that the method's predicate excludes is named as excluded, so the reader can tell which member the predicate did not reach.
- **A predicate in a method holds for the members it is applied to, or the method says where it does not hold.** "Checked each against the section it supersedes" is false of an amendment that supersedes nothing, and false of one that states a consequence. **The method says which members the predicate reaches and which it does not.**

**The rules added after the round-twenty-three round, and why.** The twenty-third round was a measurement rather than a hunt, and the measurement says why rounds thirteen to twenty-two each produced a Substantive finding: every one of those findings was a **copy** that had drifted from the original, and the fix for a round's finding created a fresh copy, so the standing population of copies did not shrink. The copies had a growth engine — the version-history table gained a row for every review round, and the new row quoted the row it corrected, so the two rows contradicted each other. The corpus's convention, measured on the two documents this batch edits and on RFC-0984 as a control, is about one version row per published revision — 1.07 rows per commit for RFC-0985 and 1.08 for the control, and the excess over one comes from one commit that added two rows in RFC-0985 and from two commits that added two rows each and one that added none in the control — and the batch was adding one row per review round.

- **A fact lives in one place.** A version row states what changed in the document, and it does not quote another row of the same table; a sweep note states the site's claim, not a restatement of the record's acceptance. **A correction removes the copy and states the fact at its home**, because correcting the copy leaves the population unchanged.
- **A version row names another row, or it names the document's earlier text — and only the first is a copy.** A row that says "the v0.3.0 text refused X" states history: a published revision's text is fixed, so the reference cannot drift however the document is edited afterwards. A row that says "the v0.3.0 row said X" copies that row, and the row it names is rewritten when its revision is corrected. Measured over `rfcs/`: **82 sibling-row references, carried by 50 rows, in 26 documents** (23 Accepted, two Draft, one Final), 9 references to an earlier revision's text in 9 rows of 4 documents, and 15 references naming themselves, in 14 rows of 8 documents. The measurement is executable — `python3 scripts/lint-version-row-copies.py --measure` prints every figure — and the gate scans every data row of a version-history table, not only the rows whose version cell is a plain version, because the corpus also writes that cell as a decorated revision (`1.9.2-r11`), a date (`2026-08-02`), a dash (`—`) and a word (`Accept`), and a copy sitting in a decorated row is a copy. **The rule names the sibling row, and the sentence says which of the two it means.** The count is of references, and the rows are counted separately: a row that names two siblings holds two references.
- **The rule's reach is measured, not asserted.** A version binds to the word "row" through a short phrase, and how long a phrase is a choice. The lint prints the population it finds at each width: 47 references at no intervening word, 62 at one, 64 at two, 65 at three and 65 at four, so the population stops growing at three words and the rule's width of two leaves one reference unreached. **A rule whose reach is a number someone wrote down is a claim; the number belongs to the tool.**
- **A version history records published revisions.** A batch adds one row for the revision it publishes, not one row per review round, and a document that has never been published carries one row.
- **A quoted predicate names something that exists in the tree.** "The literal it is pinned to" named no literal: no revision of RFC-0985 pins a hexadecimal value, and the tree carries no retention-chain code, so rounds twenty and twenty-one argued about a predicate with no referent. **A predicate that a sentence quotes is checked against the tree before it is written**, the way a quote is.
- **A copy class gets a gate, and the gate is witnessed failing.** A rule that names a class nobody can see is a rule nobody applies: the three version lints read the version column, not the row text, so the class this batch's own edits produced was invisible to all of them. `scripts/lint-version-row-copies.py` reads the row text and reports a row that names a sibling row of its own table; its failure was witnessed on a fixture carrying the exact shape the DID batch shipped, and its passage on the shape the batch corrected it to. **A gate that has never been observed to fail is not a gate.**

**The rules added after the round-twenty-seven round, and why.** The round-twenty-seven lens found that the copy-class gate reported the class it named and could not see all of it: the corpus held at least seven further instances in shapes the rule could not read — "v1.8.0's row", "v0.15's own row", "the rows for v0.14, v0.15, v0.16 and v0.17", "prior version rows 0.2-0.5/1.1/1.2.0/1.2.1" — and each of those named a sibling row of its own table, which is the exact drift the gate exists to catch. The gate's stated limit did not disclose them, so the population every artifact quoted was an undercount and the limit was the wrong limit.

- **A rule's reach is derived from the corpus's shapes, not from the shapes its author thought of.** The rule read the singular "the v2.4 row" and the plural "the 1.2.0, 1.4.0 and 1.6.0 rows" in one order only; the corpus wrote the plural in both orders, with a possessive, with a noun inside the binding phrase, and with a list introduced by "rows for". **The population is found by reading the corpus for the class, and the rule is written to cover what the reading found** — a rule written from the author's own examples of the class names one shape of it and reports a fraction of the class as if it were the class. The rule's own reach is then measured at each width, and the width is a choice the measurement records.
- **A gate's stated limit must name the population it does not reach.** The lint's docstring claimed that the reach was "stated here rather than hidden", and the statement was the wrong population. **A limit that names a population nobody re-read is not a limit; it is a second copy of the class the gate reports, and it drifts the same way.** The unreached population is a measurement the tool prints, not a sentence beside the code.
- **A figure that a document quotes is re-read by running the tool, or it is not a measurement.** The batch's central executability claim — that `--measure` prints every figure the artifacts quote — was false: the tool printed none of the status split, the decorated-row copies, the plural instances, or the frontmatter and duplicate-row counts, and the documents quoted all four. **A blanket "every figure" claim is the widest claim in the batch and is the one most likely to be false, because the tool is written before the prose and the prose grows.** Each figure is either printed by the mode or dropped from the prose.
- **A name that states a count states the count the tool produces.** The mission's slug said forty-eight while the same file's description said forty-nine and the tool produced forty-nine; adding the plural rule moved the count again and the slug stayed. **An identifier that carries a count is a copy of a number, and it is the one copy no tool re-reads.**
- **A mechanism is not a place a derivation yielded.** The record's closure enumerated the lint script among the DID-wire-form sites, and the sixth search the record states yields rows, not the lint. **A gate belongs to the documents the change touches and to the sweep; a closure enumerates the population the claim ranges over.**

**The rules added after the round-twenty-eight round, and why.** The round-twenty-eight lens found that the batch's central executability claim was false: the mode printed a "qualified references" line whose value was fixed by the rule that produced it, so the line was zero by construction and the record's quoted figure of 1 for that class could not be reproduced by the tool. It also found a rule that read one side of a shape and not the other, a stale list that called a changed row a fixed one, and a redirect repair that was worse than the defect it replaced. The rules below are what that round taught.

- **A measurement that cannot be anything else is not a measurement.** The lint's `--measure` printed a "qualified references" line — a version and the word "row" one or two words apart — and the line was zero by construction, because the rule binds a version to "row" through up to two intervening words and so already reads every reference that shape could name. The record quoted a figure of 1 for that class, and the tool printed 0: the two could not both hold, and the record's figure was the one that was true. **A measurement whose value is fixed by the rule that produces it measures nothing, and a document that quotes a figure from such a line is quoting a number the tool cannot produce.** The line was replaced by one that counts a population the rule does not decide: the references it excludes.
- **A rule that reads one side of a shape misses the other side.** The redirect rule read the words between a version and "row" and not the words after, so "the 1.0 row of the other table" was reported as a copy of a sibling row of the version-history table; and the attribution rule required a possessive apostrophe, so "RFC-0856 1.2.0 row" was reported although "RFC-0856's 1.5.0 row" was not. **A shape the corpus writes both ways is one shape, and a rule that reads one spelling of it reads half the class.**
- **A nearby word is not a binding, and a window of words is not a phrase.** Widening the redirect to a window of words after the noun excluded a genuine copy: a sentence that named a sibling row and went on to cite "§2.5's disambiguation table" was read as a reference to that table's row. The repair — a window wide enough to catch "the 1.0 row of the other table" — was worse, because the window reached past the noun's own clause into the next sentence and bound a prepositional phrase to whatever subject it followed: "the v45 row says X, as recorded in the results table" names a sibling row, and the window hid it. **A redirect is a phrase that binds the noun, and it begins at the noun.** The rule now requires the phrase to start where the noun ends and to name the table through a preposition; the round-twenty-nine round then required the word to be a noun and not an adjective, on both sides of the noun.

**The rules added after the round-twenty-nine round, and why.** The round-twenty-nine lens found that the round-twenty-eight repair to the redirect had introduced a worse defect: a window of words wide enough to catch a redirect that stands after the noun also reached past the noun's own clause into the next sentence and hid genuine copies. It found a measurement that applied one filter fewer than the gate, a sub-figure no corpus cell could satisfy, and a version token the rule read in one order and not in the other. The rules below are what that round taught.

- **A row that changed is not a row that was fixed.** The stale-baseline list was computed as "the baseline signature differs from the current one", so a row edited to name a different sibling appeared as both a new finding and a fixed one. **A list that reports two states of the same object under one name reports the state that is not there.**
- **A measurement must use the rule it measures.** The mode printed the population the rule excludes by applying a narrower filter than the rule does, so the count could not detect a class of exclusion the rule performed. **A measurement that applies different filters from the mechanism it measures is a measurement of something else.** The count is now produced by the same helper the gate uses, so the two cannot disagree.
- **A sub-figure that no corpus cell can satisfy is zero by construction.** The redirect's sub-split asked whether a phrase named the version-history table, which no cell in the corpus does, so the number was always 0 and said nothing. **A sub-figure is a measurement only when the population it names can be non-empty.** It now splits by where the redirect was found — before the noun or after it — and both sides are real.

**The rules added after the round-thirty round, and why.** The round-thirty lens found no Substantive finding and four smaller ones, and all four were the same shape: a rule that was correct on the side the author had tested and wrong on the side he had not. The standalone-word guard was on the leading redirect and not the trailing one; the hyphen was excluded from "standalone" on both, so a compound that NAMES a table ("the v45 data-table row") was reported as a copy; the guard that exempts this document's own version-history table did not recognise the demonstrative ("the v45 row of this table"), so a row pointing at its own table was dropped; and the redirect count applied one filter fewer than the gate. The rules below are what that round taught.

- **A rule that is right on one side of a shape is right on neither.** The trailing redirect matched "data" with a bare word boundary, so "the v45 row of the data-driven note" was excluded while the leading "the v45 data-driven row" was reported — the same compound, two answers. **A rule is tested on every shape it distinguishes, or the shape it was not tested on is the one that decides.**
- **A hyphen is not the test; the word's job is.** "data-driven" is an adjective on the row and names no table; "data-table" names a table. Excluding the hyphen from the word made both of them adjectives, and a hyphenated spelling of the docstring's own example was reported as a copy. The rule now reads the word's job: a word followed by a hyphen is an adjective, a word followed by anything else is a noun, and the word must be a word of its own — "metadata" ends with the letters "data" and names no table. **A compound is read by what it names, and the word is read by the whole word.**
- **A rule that exempts this document's own table must recognise every way the document says so.** The guard knew "version history", "VH" and "changelog", and not "this table" — so the row that pointed at its own table, the one shape that is certainly a copy, was the one shape the guard dropped. **An exemption is as wide as the thing it exempts.**
- **The two rules of the tree are read together.** The measurement that counts what the rule excludes applied one filter fewer than the gate, so it could report a population the gate never excluded; and the docstring offered a worked example the rule's own reach cannot match, three intervening words against a width of two. **A measurement and a worked example are both claims about the mechanism, and both are checked against it.**
- **Each round's rules are filed under that round.** Three rounds' rules sat under one heading, so the tree could not show which round produced which rule, and a reader checking one round's repair found it under another round's. **A learning that is not filed under the round that taught it cannot be checked against that round.**

**The rules added after the round-thirty-one round, and why.** The round-thirty-one lens found no Substantive finding and three smaller ones, and each was a claim the tree could not re-read: a census no tool printed, a counter whose label named a proposition it did not count, and a witness nobody could open. The lint's docstring said the corpus writes a row's key as a bare integer in "eighteen of its documents" and that RFC-0909's table is "keyed 1 to 69" — no `--measure` line printed either figure, the phrase named two different populations (eight documents write the key with no "v" at all, eighteen write it as an integer with no dot, v-prefixed or not), and the largest such key in the corpus is 69, in RFC-0909's table, which carries 57 rows. The printed line "rows whose text sits in the last cell and not the third" counted rows whose third cell differed from the last, which is a different proposition from where the row's text sits. And the fix record claimed the lint's failure was witnessed on a fixture that had been built in a scratch directory and deleted, so the claim could not be re-read by anyone.

- **A census states the definition it counts under, and the tool prints it.** "Eighteen of its documents" was true of the population of tables whose key is an integer with no dot and false of the population of tables whose key carries no "v", and the docstring used the first population's number while using the second population's phrase. **A population is named by the test that selects it, and a count that no tool prints is a number someone typed.**
- **A counter's label states the proposition it counts.** The line said where the row's text sits and the counter asked whether two cells differed; the two agree often enough that the count looked plausible and the proposition was never tested. **A label is a claim about the counter beside it, and the two are checked against each other.**
- **A witness lives in the tree, and it is run.** A fixture built in a scratch directory, witnessed once and deleted is a claim about a check, not a check. The two fixture corpora under `scripts/lint-version-row-copies-fixtures/` are committed, each carries an empty baseline, and the Lint workflow runs both on every push — the first must fail and the second must pass. **A witness that cannot be opened by the next reader is a witness to nothing.**

**What these rules do not check, stated plainly.** The `closure`'s `derivation` is checked for being present and not empty; the validator does not re-run it, so a derivation that names no search passes the gate, and only the lens can see it. A member is covered when its text appears in the name of a swept site — a substring match — and the rule does not judge whether that site really covers the member. A layer's `shared_mechanism` is checked for being named, not for naming a mechanism that exists, so a layer that binds nothing passes the check. The enumeration's completeness is not checked at all: the rule runs from the members to the sweep and not from the population to the members, so an enumeration shorter than the claim passes. These four limits are in `KNOWN_LIMITS`, so the boundary cannot drift silently, and the self-test fails if a documented limit stops being a limit. Two more limits came with the DID batch's rules. **A claim's breadth is not judged**: the rule checks that a claim names a source and a measurement, and not that the claim says no more than its source says, so a restatement wider than the document it cites passes. **A disposition's adequacy is not judged**: a finding is reconciled by being named in the batch's sweep, in the conflicts, or in the out-of-scope notes, and the rule does not read what that note says, so a reconciliation that says nothing passes. Both are in `KNOWN_LIMITS`, and both are the lens's question: does the claim say more than its source, and does the reconciliation actually reconcile. Three more limits came with the protocol batch's rules. **The alias rule compares the static text of the rules' messages**: two rules whose messages differ only in a dynamic part share that text and are refused together, so the refusal cannot say which of them was the one no fixture reached. **The derivation rule sees the name of a member after its location and requires a boundary after it** — so a derivation that names a member in other words is not caught. **A claim's document quote is verified when the quotes are verified and not when the record is checked**, because the record check reads no file: a claim whose document does not carry its sentence passes the record check and is caught by the quote verifier; the quote must be a sentence of at least four words and twenty characters, and it is checked for presence and not for making the claim. The same boundary applies to `falsification`: the `outcome` is checked for being stated, not for being true, and re-running the deletion is the lens's work. `purpose`, `scope`, `class` and `qualifiers_present` are checked for being present and not empty; **whether the stated proposition is the right one, and whether the answer is true, is the reader's job** — the same boundary `finding`, `method` and `counterexample` have always had. The validator cannot read the RFCs, so a record that answers `yes` where the site does not carry the qualifiers passes the gate, and a note that is present but says nothing — a dash, a word — passes the rule that requires one, while a note that is empty or only whitespace is refused. That is the honest limit of this round, and it is the lens's question to ask, not the gate's. The rule-level coverage gate attributes a rule to the fixture that names its message, and the attribution rests on the expected text being a substring of the message: a fixture whose expected text is not a substring of the message it expects names no rule, and a rule such a fixture should have caught is reported as unasserted rather than silently covered. The switch-off is **message-local** — it removes the messages a rule produces and does not re-run the code path that produced them, so a rule whose absence would change what a later rule reports is not measured by that later rule's messages. Two templates that match a message equally well leave it unowned, and an unowned message belongs to no rule, so it is never the evidence that a rule is covered. The gate does not see the self-test's own messages — the ones about the fixture table — because it counts the problems the validator reports about a record. The check on the fixture table compares the table **as it stands** against a shape written down beside it, so it sees the table the interpreter builds and not the source that built it: a table assembled by any route is compared like any other, and one whose group was emptied, replaced or added to is a difference the self-test names, as is one whose group was shadowed unless the two definitions carry the same labels and assert the same rules. What it cannot see is that last case — the table then looks exactly as written down, and the body that never runs is not in the digest — and it cannot see a table that is _changed after_ the comparison runs. The shape is a written-down claim — a fixture added without the shape being updated fails the self-test and names the group, which is the intended direction, but the shape itself is asserted by the author and is not derived from the table. The requirement-level gate switches one call site off at a time and watches the fixture battery: a call site is covered when a fixture's expected text is carried by a message that the call site produced and by no message once the call site is off. The switch-off is message-local and value-preserving — the call still runs and still returns what it returned, so the checks that read its value keep reporting and the only messages that go away are the ones the call site itself produced — so what the gate measures is the call site's own check and not what a later rule would have reported. The gate rests on two substring matches — the expected text must be a substring of the message, and the message must be one the call site produced — so a fixture whose expected text is carried by another call site's message as well does not tell the two apart, and the call site is then reported as one no fixture exercises. The refusal of a fixture whose expected text is carried by two different requirements' messages belongs to a different gate: the requirement attribution gate switches the key off rather than the call site, and it refuses that shape at the key. The unit is the call site — the function, the key, the lines and the helper — and not the key and not the pair of function and key: two calls that enforce the same key produce the same message text, and two calls in one function that enforce the same key are two call sites, so a gate that reads the key alone cannot see a new check under a key another check already enforces, and a gate that reads the pair alone cannot see a second check in the same function. **A member that no layer binds is not caught**: the layer rule runs from the layers to the members and not from the members to the layers, so a member outside every layer passes the gate, and a closure that names more members than its layers bind is not reported. That is the thirteenth documented limit. These are the gate's blind spots, and they are written down here so they are not rediscovered as defects.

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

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

**Any change that alters what an implementer must build, compute, encode, compare or refuse requires a fix record before it is committed.** Records live in `docs/05-process/fix-records/` and are committed **in the same commit as the fix**. The validator checks the model of the fix, not the wording of a document.

```bash
python3 scripts/fix-protocol.py new <date>-<slug>     # scaffold, incomplete by construction
python3 scripts/fix-protocol.py check                 # must be run before committing
python3 scripts/fix-protocol.py verify-quotes         # every authority_quote read back from its source
python3 scripts/fix-protocol.py self-test             # proves the validator can fail
```

### Procedure

1. **Write `acceptance` before editing.** State the property the mechanism must establish, not that the finding's site now reads correctly; `acceptance_test` says how it was tested.
2. **Enumerate `cases`.** Cover first, normal, boundary, absent and refusal; resolve every symbol to bytes, a value, a source or a decision and quote the authority sentence you actually read.
3. **Make the edit, then re-audit the sentences the edit adds.** A repair is new text: run the pre-round self-audit battery (`docs/BLUEPRINT.md` §Pre-round self-audit battery) over the changed and newly written sentences and record the states tested in `acceptance_test`.
4. **Derive the population and the sweep independently of where you wrote.** State the universe, the derivation, its output and the members; every member is named by a swept site, and every derived or changed location that is not a member goes in `closure.non_members` with the reason.
5. **Record `claims`.** Each claim names its document, its authority source, the document's own quoted sentence and how it was measured; one behavior per claim.
6. **Add a `falsification` for each refusal.** Name a declared case, the check, the witness that reaches its branch and what changes when the check is deleted.
7. **Reconcile `class_sweep` and `conflicts_checked`.** A compatible conflict needs the bypass actually attempted and why it failed.
8. **Attack `surface_added`.** Each new or widened normative surface states its purpose and the bypass attempted against the post-edit text; a `kind: must` surface names its party and the held object, which must be in `objects_touched`.
9. **Answer `divergence`.** Could two implementations holding identical inputs reach different outcomes? `yes` or `unknown` fails.
10. **Run the gates, then one independent lens before committing.** Run `fix-protocol.py check`, `verify-quotes` and `self-test`; the lens is read-only and its verdict is FAIL iff at least one Substantive finding (CRITICAL/HIGH/MEDIUM) exists.

Quotes in a record are evidence anchors read back by `verify-quotes`, not a quote store. Full field reference — including the predicate-symbol fields (`evaluated_at`, `reads`, `when_absent`) — the independent-lens brief, the single-source rule gate (`scripts/lint-rule-copies.py`), the validator's limits (`KNOWN_LIMITS` in `scripts/fix-protocol.py`) and the history behind these rules are in [`docs/05-process/fix-protocol.md`](docs/05-process/fix-protocol.md).

### Behavioral rules that generalize

- **A stated guard is tested against the shape it claims**, not only read; a regex with a word boundary after punctuation is run against its own example, and a keyword guard admits the forms valid code or documents actually take.
- **An edge-case claim is tested with a following construct**, not only in isolation; state the edges a scanner does not cover instead of claiming completeness.
- **A guard is tested on the combinations it admits.** When a pattern accepts independent optional qualifiers, line breaks or alternative layouts, exercise them combined and wrapped, with a construct starting on any later line the scanner resumes from; include escaped-delimiter literals when testing a literal stripper.
- **A reference is by name, not by shifting line number.** A disposition names the claim or guard it fixes; a line number in a record or RFC goes stale on the next edit, and a "not searched" claim names the exact lines the scanner excludes.
- **A count is re-greaped wherever it appears**, and the number beside a list is checked against the list. A claimed measurement is re-run before it is stated.
- **A claim names one guard or behavior and quotes it.** A claim naming two guards is split into one claim per guard; a correction reaches every copy of the description — prose, tables, docstrings, acceptance, sweep assertions and protocol rules.
- **A population is derived, not remembered.** State the universe and the derivation; a member is named by a swept site; a location the derivation yielded but the claim does not range over is a documented non-member.
- **A relation checked one direction is half a relation.** Prefer one source of truth over two lists that must agree, and say which relation the code actually has.
- **A check is only a check if removing it fails a witness.** Every rule needs a fixture that asserts that rule, and legal records must still pass; a rule the fixture only satisfies by accident is untested.
- **A fix reproduces its own defect class.** Name the class and sweep the document for it, then attack the surfaces the repair adds rather than only the claim it repairs. A repair is new text and gets the same audit: the pre-round self-audit battery in `docs/BLUEPRINT.md` runs over the added sentences before a lens round.
- **A necessity word is a claim that no exception exists.** `only when`, `iff`, `the only`, `only permitted` and `refused only` are written only after testing the boundary and every state the document permits; a sufficient condition written as necessary is the most frequent Substantive finding. A repair that adds an exception re-reads every necessity word that mentions the same bound.
- **A MUST ranges over a reachable state and names the operation that restores it.** If the document permits a state where the required object is gone (evicted, refused, restarted) or a target the protocol cannot reach (below `last_accepted`, `g = 1`, `last_accepted = None`), qualify the MUST, delete it, or state the permanent loss — never name a recovery path the protocol does not define.
- **A wire-format rule states the decoder's refusal alongside the encoder's order.** An ordering or canonicality stated only for the writer leaves a reader free to accept a non-canonical list or re-encode before verifying; every new refusal, ordering or tie rule adds its refusal, tie or boundary vector.
- **An acceptance-edit row names every copy of the replaced sentence in the target RFC**, found by grepping its distinctive phrase, not only the section the finding cited; and a claim about shipped fields quotes the shipped type, not the RFC's paraphrase.
- **A bound is tested through every exception its own sentence grants.** Enumerate the escape hatches a MUST or cap names (a party-controlled sequence, arrival source, eviction, reply-limit or malformed drop, or candidate budget) and try each; an exception controlled by the bounded party voids the bound, and a rule in another section that drops the same obligation contradicts it. Test the formula at its boundaries and in the state the spec allows after an event (index below the window, a short chain, after eviction and re-acceptance, threshold 1 or n).
- **A determinism claim enumerates its inputs and excludes Class C selection.** State the fixed inputs (bytes, authority, caller mission context, held state, current_epoch) and never say "only"; name every Class C step (delivery order, duplicate-root candidate order, rate windows, timeouts, responder choice) and say it decides which candidates are attempted or chosen, not the verdict on one fixed candidate.
- **A provisioning or sourcing MUST is not an acceptance predicate.** Acceptance is enforced from bytes, authority, held state and current_epoch; a requirement about where a node obtains bytes, what it persists or whose channel it trusts is a local SHOULD or operator measure, or it must add an explicit deterministic input and error variant. Record the replay or recovery residual when the source cannot be authenticated.
- **A decision-table cost is derived from the stated authority, not from a neighbouring tolerance.** Q2 is the keys or quorum the spec requires to forge (for example threshold, not n - threshold, the liveness withholding bound), Q1 names attackers only, and Q3 must not claim a gain Q4 or Q5 deny.
- **A fact lives in one place.** A version row records published revisions, not one row per review round; a derived label keeps the same members as the gate it renders.
- **Drift is a falsehood in a document this round does not edit.** A problem in a document the record names among its own is the record's own defect.
- **A note says what it means.** The validator checks presence, not truth; the lens checks whether the proposition is right and the reconciliation reconciles. Quotes are evidence anchors that `verify-quotes` reads from source, not a substitute for derivation or measurement.
- **The lens finds what the author cannot.** Run one read-only lens before committing; its brief separates already-known/backlogged from questions earlier lenses asked, and asks at least one new question. Re-derive numbers and re-run searches in the brief.
- **`kind: editorial` needs only `sweep` and `divergence`.** Do not charge a wording or derived-text correction for mechanism checks; the test is whether the change alters what someone must build or must refuse.

**Stop growing the author side.** A new field the author fills in cannot substitute for the independent lens or a mechanical coverage gate. Add a general behavioral rule only when it changes what a future fix must do; incident detail belongs in the RFC's review section and the fix record, not appended to this file. These rules were added after the RFC-0854p-b review rounds: bounds, determinism inputs, provisioning MUSTs and decision-table costs after six rounds, and necessity words, reachable-state MUSTs, decoder obligations and accepted-RFC copy sweeps after eleven, when the same families were found inside the sentences written to close the previous round. The pre-round self-audit battery in `docs/BLUEPRINT.md` §Pre-round self-audit battery carries the procedure.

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

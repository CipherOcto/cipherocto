# Mission: 0851p-a — Trust UX (web-of-trust visualization)

## Status

Open (2026-06-16) — post-launch

## RFC

RFC-0851p-a (Networking): Network Bootstrap — §"Future Work"

## Summary

A `dot-trust graph` CLI command that renders the web-of-trust graph (the `signed_by` relationships between peers) as ASCII art or DOT (Graphviz) format for operator inspection. This is an operator/UX tool, not a security feature — it helps operators visualize who trusts whom, identify isolated clusters, and find "celebrity" peers (high in-degree = many peers trust them).

## Design

1. New binary `octo-trust` (or subcommand `octo-cli trust graph`).
2. Reads the local trust store (peers and their `signed_by` chains).
3. Computes the trust graph.
4. Renders as:
   - ASCII art for terminal display (limited to ~50 nodes)
   - DOT (Graphviz) format for large graphs (pipe to `dot -Tpng` for visualization)
5. Options:
   - `--root <peer_id>` — show only the trust tree rooted at `peer_id`
   - `--depth <N>` — limit tree depth (default 3)
   - `--format ascii|dot` — output format (default ascii)

## Acceptance Criteria

- [ ] `crates/octo-bootstrap-cli/src/trust_graph.rs` — graph renderer
- [ ] `dot-trust graph` CLI command
- [ ] `--root`, `--depth`, `--format` options
- [ ] Unit tests: ASCII output for 5-node graph, DOT output for 100-node graph
- [ ] Documentation: example output in `docs/operations/trust-graph.md`

### Implementation Guide

Reference: `petgraph` crate (graph data structure); Graphviz `dot` binary (for DOT format).

### Type Coverage

| RFC-0851p-a Type                               | Implemented By |
| ---------------------------------------------- | -------------- |
| `dot-trust graph` CLI subcommand               | This mission   |
| `crates/octo-bootstrap-cli/src/trust_graph.rs` | This mission   |

## Dependencies

No technical dependencies; depends on the operator having a populated trust store. No prerequisite missions; this is a UX tool.

## Claimant

(none — Open mission)

## Pull Request

(none — Open mission)

## Location

`crates/octo-bootstrap-cli/src/trust_graph.rs` (new).

## Complexity

Low (~250 lines; graph computation, ASCII renderer, DOT formatter).

## Prerequisites

None

## Notes

### Why ASCII + DOT?

ASCII works in any terminal; DOT (via `dot -Tpng`) produces publication-quality images. Both formats are useful.

### Why no GUI?

GUIs are a deployment burden. CLI + DOT format works on any server.

## Mitigates

Operational visibility (not a security issue).

## Deadline

Post-launch

### The first acceptance criterion names a crate that does not exist (2026-12-09)

The first criterion names a renderer module inside an `octo-bootstrap-cli`
crate. No such crate exists under `crates/`, no `octo-bootstrap*` or
`octo-trust*` directory is present, nothing in the workspace `Cargo.toml`
declares such a member, and neither binary name the design offers appears
anywhere in the tree.

The mission's own §Design offers a different home for the same surface: a new
binary, or a subcommand on the existing CLI. `crates/octo-cli` does exist, so
the criterion and the design disagree about where the renderer belongs.

Two further facts bear on whether this is claimable:

- §Implementation Guide references `petgraph`. It is not a dependency of any
  crate in the tree, so the guide's reference implementation is unavailable
  without a new dependency.
- §Status reads "Open (2026-06-16) — post-launch". The tree is pre-production
  and has no launch, so the deferral this status records has no referent.

The RFC dependency is satisfied. This is recorded rather than implemented:
the first criterion cannot be satisfied as written, and choosing between
creating a new crate and using the existing CLI is a decision about where a
new surface belongs, not a mechanical fix. The mission's status is unchanged.

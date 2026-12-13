---
id: FIXTURE-SHIPPED
title: Fixture — a newest row that quotes the row it corrected
status: Draft
version: 0.2.0
---

# Fixture — a newest row that quotes the row it corrected

This file is a FIXTURE, not an RFC. It is not published and it is not part of
the RFC corpus. Several lints in this tree scan the whole tree for markdown
and so read this file; they bind nothing here, and it must stay that way. It
exists so that the copy gate's failure can be witnessed from the tree rather
than from a scratch directory that no later reader can open.

It carries the shape the DID wire form batch shipped: a version-history table
that grew a row per review round, whose newest row QUOTES the row it
corrected. The quote is what the gate reports — a row naming a sibling row of
its own table — because the row it names is rewritten when its revision is
corrected, and the two then say opposite things about the same fact.

The lint is expected to FAIL on this corpus, and to name this file.

## Version History

| Version | Date       | Changes                                                                                                                              |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| 0.2.0   | 2026-12-11 | **The retention window is corrected.** The v0.1.0 row states that the window is thirty days, and this row corrects it to sixty days. |
| 0.1.0   | 2026-12-11 | Initial draft. The retention window is thirty days.                                                                                  |

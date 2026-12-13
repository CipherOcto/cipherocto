---
id: FIXTURE-CORRECTED
title: Fixture — a newest row that states what changed
status: Draft
version: 0.2.0
---

# Fixture — a newest row that states what changed

This file is a FIXTURE, not an RFC. It is not published and it is not part of
the RFC corpus. Several lints in this tree scan the whole tree for markdown
and so read this file; they bind nothing here, and it must stay that way. It
exists so that the copy gate's PASSAGE can be witnessed from the tree.

It carries the shape the DID wire form batch corrected its rows to: the
newest row states what changed in the document and quotes no other row of the
table. A fact lives in one place — the document's text — and the row says
what changed.

The lint is expected to PASS on this corpus, and to name no file.

## Version History

| Version | Date       | Changes                                                          |
| ------- | ---------- | ---------------------------------------------------------------- |
| 0.2.0   | 2026-12-11 | **The retention window is corrected.** The window is sixty days. |
| 0.1.0   | 2026-12-11 | Initial draft.                                                   |

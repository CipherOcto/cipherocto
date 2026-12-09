#!/usr/bin/env bash
# scripts/vh_heading_pattern.sh
#
# Sourced fragment. NOT executable on its own and NOT a guard: it defines one
# variable and nothing else. Every guard that needs to recognise a Version
# History heading sources this file instead of writing the alternation out
# again.
#
# WHY THIS FILE EXISTS
#
# The alternation used to be written out once per guard. It was written three
# times and the copies silently diverged: a shape added to one copy and not the
# others is invisible, because a guard that cannot read a heading reports
# nothing about the file, so the omission is indistinguishable from a clean
# corpus. A shape was once missing from every copy at once — `## §6 Version
# History` — and both guards were blind to the same two files. Adding a shape
# now costs one edit here, and the guards cannot disagree.
#
# THE FOUR SHAPES THIS CORPUS WRITES
#
#     ## Version History          bare
#     ## 6. Version History       numbered top-level section
#     ## §Version History         section sign
#     ## §6 Version History       section sign BEFORE the number
#
# `## Changelog` is accepted as the equivalent heading in every shape.
#
# WHY THE NAIVE PATTERNS MISSED TWO OF THEM
#
# `^## (Version History|Changelog)$` matches only the bare shape. The corpus
# numbers its top-level sections, so the same table is written `## 6. Version
# History`: 14 Accepted RFCs carry a populated, numbered Version History and
# were reported as having none at all.
#
# It also writes the heading as `## §Version History`. The first fix listed
# `§Version History` beside `6. Version History` as two alternative arms, which
# recognized three of the four shapes this comment names — it had no arm for
# `§6 Version History`, where the sign leads. Two files in the corpus write
# that form, and neither had its Version History read at all.
#
# Both signs are therefore optional and independent, and the number is optional
# rather than required, so this only ever recognizes more than the bare form:
# verified across the whole tree, files newly recognized, none lost.
#
# USAGE
#
#     _vh_lib="$(dirname "${BASH_SOURCE[0]}")/vh_heading_pattern.sh"
#     [ -f "$_vh_lib" ] || { echo "FAIL: $_vh_lib not found" >&2; exit 1; }
#     . "$_vh_lib"          # defines VH_HEADING
#
# Source it and fail closed if it is missing. A guard that cannot read its
# pattern must not quietly fall back to no pattern at all.
#
# VH_HEADING is an ERE. Use it as `grep -E "$VH_HEADING"` or pass it into awk
# with `-v h="$VH_HEADING"` and match `$0 ~ h`. It carries no backslash escapes
# beyond `\.`, which awk accepts through `-v`.
VH_HEADING='^##+ (§)?([0-9]+(\.[0-9]+)*\.? )?(§)?(Version History|Changelog)'

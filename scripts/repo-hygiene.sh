#!/usr/bin/env bash
# Checks the owner's hard rules for this public repo, deterministically:
#   1. every commit in the range is authored by the project identity;
#   2. no commit message carries co-author or tool attribution lines;
#   3. no company material (design docs, plans, reviews, agent scratch) is tracked.
# Usage: scripts/repo-hygiene.sh <base-ref>   (checks <base-ref>..HEAD)
set -euo pipefail
base="${1:?usage: repo-hygiene.sh <base-ref>}"
want="112261370+glar3@users.noreply.github.com"
fail=0

# A base that doesn't exist would make the range empty and pass silently.
if ! git rev-parse --verify --quiet "$base^{commit}" >/dev/null; then
  echo "::error::repo hygiene: base '$base' isn't a commit here (fetch it first)"
  exit 1
fi
# Listed up front, so a git failure stops the script instead of looking like
# an empty range.
authors="$(git log --format='%h %ae' "$base..HEAD")"
shas="$(git log --format='%h' "$base..HEAD")"
count="$(git rev-list --count "$base..HEAD")"

while IFS=' ' read -r sha email; do
  [ -n "$sha" ] || continue
  if [ "$email" != "$want" ]; then
    echo "::error::commit $sha is authored by $email, not the project identity"
    fail=1
  fi
done <<< "$authors"

while read -r sha; do
  [ -n "$sha" ] || continue
  # grep reads the whole message (no -q): with pipefail, an early exit could
  # make git log fail with SIGPIPE and hide the match.
  if git log -1 --format=%B "$sha" | grep -iE '^(co-authored-by:|.*generated with \[|.*noreply@anthropic\.com)' >/dev/null; then
    echo "::error::commit $sha has a co-author or tool attribution line"
    fail=1
  fi
done <<< "$shas"

if git ls-files | grep -E '^(docs/|notes/)|(^|/)\.superpowers/|(^|/)drakos-company/' ; then
  echo "::error::company material is tracked in the app repo (listed above)"
  fail=1
fi

[ "$fail" -eq 0 ] && echo "repo hygiene: ok ($count commits checked)"
exit "$fail"

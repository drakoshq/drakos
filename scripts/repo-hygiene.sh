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

while IFS=' ' read -r sha email; do
  if [ "$email" != "$want" ]; then
    echo "::error::commit $sha is authored by $email, not the project identity"
    fail=1
  fi
done < <(git log --format='%h %ae' "$base..HEAD")

while read -r sha; do
  if git log -1 --format=%B "$sha" | grep -qiE '^(co-authored-by:|.*generated with \[|.*noreply@anthropic\.com)'; then
    echo "::error::commit $sha has a co-author or tool attribution line"
    fail=1
  fi
done < <(git log --format='%h' "$base..HEAD")

if git ls-files | grep -E '^(docs/|notes/)|(^|/)\.superpowers/|(^|/)drakos-company/' ; then
  echo "::error::company material is tracked in the app repo (listed above)"
  fail=1
fi

[ "$fail" -eq 0 ] && echo "repo hygiene: ok ($(git rev-list --count "$base..HEAD") commits checked)"
exit "$fail"

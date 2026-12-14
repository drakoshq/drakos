#!/usr/bin/env bash
# The whole local suite, headless (never opens the app): the same checks CI runs
# before its real-app e2e jobs. Output of each step goes to target/check/<step>.log;
# the summary at the end says which steps failed.
#   scripts/check.sh            everything
#   PW_PORT=4391 scripts/check.sh   use your own preview port (parallel checkouts)
# Needs: Rust (rust-toolchain.toml), Node with `npm ci` done, and Python 3 with
# PyYAML for the workflow check (`python -m pip install pyyaml`).
set -uo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/check
failed=()
step() {
  local name="$1"; shift
  printf '%-14s ' "$name"
  if "$@" > "target/check/$name.log" 2>&1; then echo ok; else echo "FAILED (target/check/$name.log)"; failed+=("$name"); fi
}
step fmt          cargo fmt --all --check
step clippy       cargo clippy --workspace --all-targets -- -D warnings
step rust-tests   cargo test --workspace
step ui-types     npm run typecheck -w ui
step ui-unit      npm test -w ui
step ui-build     npm run build -w ui
step ui-screens   npm run test:screens -w ui
step e2e-types    npx tsc --noEmit -p e2e
step workflows    python -c "import sys
try:
    import yaml
except ImportError:
    sys.exit('PyYAML is missing: python -m pip install pyyaml')
[yaml.safe_load(open(f, encoding='utf-8')) for f in sys.argv[1:]]" .github/workflows/*.yml
step hygiene      bash scripts/repo-hygiene.sh "${CHECK_BASE:-origin/main}"
if [ ${#failed[@]} -eq 0 ]; then echo "all checks passed"; else echo "failed: ${failed[*]}"; exit 1; fi

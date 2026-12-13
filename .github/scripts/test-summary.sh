#!/usr/bin/env bash
# Keep the original log and exit status, including failures before the first test.
set -euo pipefail
suite=$1
shift
log=$(mktemp)
trap 'rm -f "$log"' EXIT
status=0
"$@" 2>&1 | tee "$log" || status=$?
{
  printf '### %s · %s\n\n' "$suite" "$RUNNER_OS"
  if (( status != 0 )); then
    echo '**Failed.** See the test step for the full log.'
    echo
  fi
  # Rust reports each test binary separately. Node 22 emits one TAP footer per file.
  awk '
    /^test result: (ok|FAILED)\./ { passed += $4; failed += $6; skipped += $8 }
    /^# pass / { passed += $3 }
    /^# fail / { failed += $3 }
    /^# skipped / { skipped += $3 }
    END {
      if (passed + failed + skipped > 0) {
        print "| Passed | Failed | Skipped |"
        print "| ---: | ---: | ---: |"
        printf "| %d | %d | %d |\n\n", passed, failed, skipped
      } else print "No test totals were reported. See the step log.\n"
    }
  ' "$log"
} >> "$GITHUB_STEP_SUMMARY"
exit "$status"

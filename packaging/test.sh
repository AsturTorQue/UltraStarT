#!/usr/bin/env bash
# Run the tests; if something fails, show which test (or compile error) as a GitHub annotation,
# so it can be read on the run's page without opening the full log.
set -u
cargo test --release --no-fail-fast 2>&1 | tee test.log
status=${PIPESTATUS[0]}
if [ "$status" -ne 0 ]; then
  grep -E "^test .* FAILED|panicked at|^error(\[|:)|^thread '.*' panicked" test.log | head -n 30 | while IFS= read -r line; do
    echo "::error title=Pruebas ($RUNNER_OS)::$line"
  done
  # the line after «panicked at» says why
  grep -A2 "panicked at" test.log | grep -vE "panicked at|^--$" | head -n 10 | while IFS= read -r line; do
    echo "::error title=Motivo ($RUNNER_OS)::$line"
  done
fi
exit "$status"

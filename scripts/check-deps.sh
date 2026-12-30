#!/usr/bin/env bash
# Checks the dependency budgets from docs/spec.md. Run through `mise run check:deps`.
set -euo pipefail

# Unique crate names that `package` pulls in at runtime, one per line.
# Extra arguments go to `cargo tree`, such as `--all-features`.
runtime_crates() {
  local package=$1
  shift
  cargo tree -e normal -p "$package" "$@" --prefix none | awk '{print $1}' | sort -u
}

# Fails when `package`, with every optional feature on, pulls a crate that is
# not in the allowed list. The default build pulls a subset of those.
check_allowed() {
  local package=$1
  shift
  local unexpected
  unexpected=$(runtime_crates "$package" --all-features | grep -vxF -e "$package" "${@/#/-e}" || true)
  if [ -n "$unexpected" ]; then
    echo "$package pulls crates outside its budget:" >&2
    echo "$unexpected" >&2
    exit 1
  fi
  echo "ok: $package depends only on its allowed crates"
}

# Fails when `package`, with every optional feature on, pulls more than `max`
# unique crates (itself included).
check_count() {
  local package=$1 max=$2 count
  count=$(runtime_crates "$package" --all-features | wc -l)
  if [ "$count" -gt "$max" ]; then
    echo "$package pulls $count crates, budget is $max" >&2
    exit 1
  fi
  echo "ok: $package pulls $count crates (budget $max)"
}

# mizzle is driver-free: its macros crate, derive-only crates, and the
# optional value crates from the spec.
check_allowed mizzle \
  mizzle-macros syn quote proc-macro2 unicode-ident thiserror thiserror-impl \
  jiff jiff-core \
  serde_json serde_core itoa memchr zmij \
  uuid
check_allowed mizzle-macros syn quote proc-macro2 unicode-ident
check_count mizzle-postgres 70
# The rct-shaped domain crate derives tables without tokio or a driver.
check_allowed rct-orders \
  mizzle mizzle-macros syn quote proc-macro2 unicode-ident thiserror thiserror-impl \
  jiff jiff-core async-trait

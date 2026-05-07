#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RUST_DIR="${SCRIPT_DIR}/rust"
ENV_FILE="${SCRIPT_DIR}/.env"

if [ ! -d "${RUST_DIR}" ]; then
  echo "error: rust workspace not found at ${RUST_DIR}" >&2
  exit 1
fi

# Load rust/cargo environment if available.
if [ -f "${HOME}/.cargo/env" ]; then
  # shellcheck disable=SC1090
  source "${HOME}/.cargo/env"
fi

# Load project env vars if present.
if [ -f "${ENV_FILE}" ]; then
  set -a
  # shellcheck disable=SC1090
  source "${ENV_FILE}"
  set +a
fi

# Avoid auth-mode conflicts: DeepSeek Anthropic compat uses x-api-key (ANTHROPIC_API_KEY).
# If both are set, prefer API_KEY and drop bearer token.
if [ -n "${ANTHROPIC_API_KEY:-}" ]; then
  unset ANTHROPIC_AUTH_TOKEN || true
elif [ -n "${ANTHROPIC_AUTH_TOKEN:-}" ]; then
  unset ANTHROPIC_API_KEY || true
fi

cd "${RUST_DIR}"

if [ "$#" -eq 0 ]; then
  cargo run -p rusty-claude-cli --
else
  cargo run -p rusty-claude-cli -- "$@"
fi

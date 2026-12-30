#!/usr/bin/env bash
# Export LINEAR_API_KEY for the Linear SDK, fetching it from Infisical when unset.
#
# In Conductor cloud workspaces the Infisical machine token for the AI project
# is injected as INFISICAL_TOKEN_AI + INFISICAL_PROJECT_ID_AI. Source before any
# Linear call:
#   source "$(git rev-parse --show-toplevel)/script/linear_token.sh"
#
# Exits 1 if no key can be obtained (when sourced, use: source ... || exit 1).

if [[ -n "${LINEAR_API_KEY:-}" ]]; then
  : # already configured (local laptop or explicit export)
elif [[ -n "${INFISICAL_TOKEN_AI:-}" && -n "${INFISICAL_PROJECT_ID_AI:-}" ]]; then
  LINEAR_API_KEY="$(
    infisical secrets get LINEAR_API_KEY \
      --token "$INFISICAL_TOKEN_AI" \
      --projectId "$INFISICAL_PROJECT_ID_AI" \
      --env "${INFISICAL_ENV:-dev}" \
      --path "${INFISICAL_PATH:-/elviskahoro}" \
      --plain 2>/dev/null
  )"
  if [[ -z "$LINEAR_API_KEY" ]]; then
    echo "Linear: LINEAR_API_KEY not found in Infisical project $INFISICAL_PROJECT_ID_AI" \
         "(env ${INFISICAL_ENV:-dev}). Add it with:" >&2
    echo "  infisical secrets set LINEAR_API_KEY=<key> --path ${INFISICAL_PATH:-/elviskahoro} --token \"\$INFISICAL_TOKEN_AI\" --projectId \"\$INFISICAL_PROJECT_ID_AI\"" >&2
    return 1 2>/dev/null || exit 1
  fi
  export LINEAR_API_KEY
else
  echo "Linear: set LINEAR_API_KEY, or run in a workspace with INFISICAL_TOKEN_AI + INFISICAL_PROJECT_ID_AI" >&2
  return 1 2>/dev/null || exit 1
fi

#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cp "$ROOT/warp/crates/warp_graphql_schema/api/schema.graphql" "$ROOT/gateway/schema/warp_schema.graphql"
echo "synced gateway/schema/warp_schema.graphql"
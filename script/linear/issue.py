#!/usr/bin/env python3
"""Fetch a Linear issue by identifier (e.g. MSG-3419).

Uses Elvis Kahoro's Python SDK `gtm-linear` (elviskahoro/sdk-python-linear) —
NOT the TypeScript @linear/sdk. The API key comes from Infisical:
source ../linear_token.sh first.

Setup (once): python3 -m venv script/linear/.venv && \\
  script/linear/.venv/bin/pip install -r script/linear/requirements.txt
Usage: script/linear/.venv/bin/python script/linear/issue.py MSG-3419
"""

import asyncio
import json
import os
import sys

from gtm_linear import LinearAPIError, LinearClient, LinearQueries


async def main() -> int:
    if len(sys.argv) != 2:
        print("usage: issue.py <ISSUE-IDENTIFIER e.g. MSG-3419>", file=sys.stderr)
        return 2
    identifier = sys.argv[1]
    api_key = os.environ.get("LINEAR_API_KEY")
    if not api_key:
        print(
            "LINEAR_API_KEY unset — source ../linear_token.sh (fetches it from Infisical)",
            file=sys.stderr,
        )
        return 2

    try:
        async with LinearClient(api_key=api_key) as client:
            queries = LinearQueries(client)
            issue = await queries.get_issue(identifier)
            if issue is None:
                print(f"issue not found: {identifier}", file=sys.stderr)
                return 1
            comments = await queries.list_issue_comments_page(identifier, first=50)
    except LinearAPIError as exc:
        print(f"Linear API error for {identifier}: {exc.message}", file=sys.stderr)
        return 1

    payload = issue.model_dump() if hasattr(issue, "model_dump") else vars(issue)
    payload["comments"] = [
        c.model_dump() if hasattr(c, "model_dump") else vars(c)
        for c in getattr(comments, "nodes", [])
    ]
    print(json.dumps(payload, indent=2, default=str))
    return 0


if __name__ == "__main__":
    raise SystemExit(asyncio.run(main()))

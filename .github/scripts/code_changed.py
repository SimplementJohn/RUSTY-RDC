"""Prints `code=true` when the changed files need the Rust jobs, `code=false` when not.

Reads changed paths, one per line, on stdin. Only paths that cannot change a build or a test
run skip the jobs; anything else, and an empty or unknown list, runs them.
"""

import re
import sys

# This script stays out, so a change that widens this list runs the Rust jobs once.
NOT_CODE = re.compile(
    r"^(docs|scripts)/"
    r"|^\.github/(ISSUE_TEMPLATE|licenses)/"
    r"|^\.github/scripts/(?!code_changed\.py$)"
    r"|^\.github/workflows/(?!test\.yml$)[^/]+$"
    r"|^\.github/(pull_request_template\.md|dependabot\.yml)$"
    r"|^(AGENTS|CLAUDE|CODE_OF_CONDUCT|CONTRIBUTING|GUARDRAILS|README|ROADMAP|SECURITY)\.md$"
    r"|^(LICENSE|NOTICE|cliff\.toml|deny\.toml|\.gitignore)$"
)


def needs_tests(paths: list[str]) -> bool:
    paths = [path.strip() for path in paths if path.strip()]
    return not paths or any(not NOT_CODE.search(path) for path in paths)


if __name__ == "__main__":
    print(f"code={'true' if needs_tests(sys.stdin.read().splitlines()) else 'false'}")

"""Checks whether a pull request is ready for review (CONTRIBUTING.md, "When a PR is ready for review").

Run by .github/workflows/pr-gate.yml: it reads the PR as data through the API and never checks out or runs code from
the PR. GitHub gives a pull request from a fork a read-only token: the answer is then only in the result of the check.

Locally, after opening a PR or before marking it ready again: `python3 .github/scripts/pr_gate.py --dry-run <number>`.
It prints what is missing and changes nothing on GitHub.
"""

import json
import os
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass, field
from typing import Any

TITLE_PATTERN = re.compile(r"^(feat|fix|perf|refactor|docs|test|chore|ci|build)(\([a-z0-9-]+\))?!?: \S")
UI_PATH_PATTERN = re.compile(r"^crates/ui/[^/]+/src/")
IMAGE_PATTERN = re.compile(r"!\[[^\]]*\]\(|<img\s|<video\s|github\.com/user-attachments/|\.(png|jpe?g|gif|webp|mp4|webm)\b", re.IGNORECASE)
NO_VISUAL_CHECKBOX_PATTERN = re.compile(r"^\s*[-*]\s*\[[xX]\]\s*no visible change", re.IGNORECASE | re.MULTILINE)

REQUIRED_SECTIONS = ("Summary", "Tests")
SECTION_ALIASES = {"tests": ("test plan", "testing", "test")}
KNOWN_SECTIONS = ("Summary", "Tests", "Screenshot", *SECTION_ALIASES["tests"])
KNOWN_SECTION_NAMES = "|".join(re.escape(name) for name in KNOWN_SECTIONS)
SECTION_HEADING_PATTERN = re.compile(
    rf"^##\s+(.+?)\s*$"
    rf"|^###\s+((?:{KNOWN_SECTION_NAMES})\b.*?)\s*$"
    rf"|^\s*(?:<details[^>]*>)?\s*<summary>\s*(?:<h[23]>)?\s*((?:{KNOWN_SECTION_NAMES})\b.*?)\s*(?:</h[23]>)?\s*</summary>\s*$",
    re.IGNORECASE,
)
SECTION_END_PATTERN = re.compile(r"^\s*(</details>|---+|[-*]\s*\[ \]\s*no visible change.*)\s*$", re.IGNORECASE)

LABEL_NEEDS_INFO = "status: needs info"
LABEL_NEEDS_REVIEW = "status: needs review"
STATUS_LABEL_PREFIX = "status: "
EXEMPT_ASSOCIATIONS = ("OWNER", "MEMBER", "COLLABORATOR")
LABEL_NO_VISUAL = "gate: no visual"
LABEL_SKIP = "gate: skip"

COMMENT_MARKER = "<!-- pr-gate -->"
DEFAULT_REPOSITORY = "SimplementJohn/RUSTY-RDC"


@dataclass
class PullRequest:
    title: str
    body: str
    labels: list[str] = field(default_factory=list)
    paths: list[str] = field(default_factory=list)


def strip_comments(text: str) -> str:
    return re.sub(r"<!--.*?-->", "", text or "", flags=re.DOTALL)


def parse_sections(body: str) -> dict[str, str]:
    sections: dict[str, str] = {}
    current_heading = None
    current_lines: list[str] = []
    for line in strip_comments(body).splitlines():
        heading = SECTION_HEADING_PATTERN.match(line)
        if heading:
            if current_heading is not None:
                sections[current_heading] = "\n".join(current_lines).strip()
            current_heading = next(group for group in heading.groups() if group).strip().lower()
            current_lines = []
        elif current_heading is not None and not SECTION_END_PATTERN.match(line):
            current_lines.append(line)
    if current_heading is not None:
        sections[current_heading] = "\n".join(current_lines).strip()
    return sections


def find_section(sections: dict[str, str], name: str) -> str | None:
    names = (name.lower(), *SECTION_ALIASES.get(name.lower(), ()))
    for heading, content in sections.items():
        if any(heading == wanted or heading.startswith(wanted + " ") or heading.startswith(wanted + ":") for wanted in names):
            return content
    return None


def check(pull_request: PullRequest) -> list[str]:
    """Returns one line per missing item, empty when the PR is ready for review."""
    missing: list[str] = []
    sections = parse_sections(pull_request.body)

    if not TITLE_PATTERN.match(pull_request.title):
        missing.append(
            "**Title**: use `type(scope): message` from the user's view, "
            "e.g. `fix(session): the connection bar no longer covers a maximized window`."
        )

    for name in REQUIRED_SECTIONS:
        if not find_section(sections, name):
            missing.append(f"**{name}**: the {name} section is missing or empty.")

    if any(map(UI_PATH_PATTERN.search, pull_request.paths)) and LABEL_NO_VISUAL not in pull_request.labels:
        visible_body = strip_comments(pull_request.body)
        if not IMAGE_PATTERN.search(visible_body) and not NO_VISUAL_CHECKBOX_PATTERN.search(visible_body):
            missing.append(
                "**Screenshot**: the change touches UI code. Add a shot of the changed area taken with `--demo`, "
                "or tick `No visible change` and say why."
            )

    return missing


def render_comment(missing: list[str], is_draft: bool = False) -> str:
    if not missing and is_draft:
        # A draft is never reviewed: say so, or the author waits for nothing.
        return f"{COMMENT_MARKER}\n**PR gate: ready for review.** Everything is there: mark the PR ready for review so a maintainer sees it."
    if not missing:
        return f"{COMMENT_MARKER}\n**PR gate: ready for review.** Thanks, a maintainer will take a look."
    items = "\n".join(f"- [ ] {item}" for item in missing)
    return (
        f"{COMMENT_MARKER}\n**PR gate: not ready for review yet.** Please add:\n\n{items}\n\n"
        "Edit the description or push, and this comment updates itself. When everything is there and the PR is a "
        "draft, mark it ready for review. The rules are in CONTRIBUTING.md under \"When a PR is ready for review\"."
    )


class GitHub:
    def __init__(self, repository: str, token: str):
        self.base_url = f"https://api.github.com/repos/{repository}"
        self.token = token

    def request(self, method: str, url: str, payload=None) -> Any:
        full_url = url if url.startswith("https://") else self.base_url + url
        data = json.dumps(payload).encode() if payload is not None else None
        request = urllib.request.Request(full_url, data=data, method=method)
        if self.token:
            request.add_header("Authorization", f"Bearer {self.token}")
        request.add_header("Accept", "application/vnd.github+json")
        request.add_header("X-GitHub-Api-Version", "2022-11-28")
        for attempt in range(3):
            try:
                with urllib.request.urlopen(request) as response:
                    content = response.read()
                    return json.loads(content) if content else None
            except urllib.error.HTTPError as error:
                if error.code < 500 or attempt == 2:
                    raise
            time.sleep(2 * (attempt + 1))

    def paged(self, url: str) -> list:
        results, page = [], 1
        while True:
            separator = "&" if "?" in url else "?"
            batch = self.request("GET", f"{url}{separator}per_page=100&page={page}")
            results.extend(batch)
            if len(batch) < 100:
                return results
            page += 1


def load_pull_request(github: GitHub, number: int) -> tuple[dict, PullRequest]:
    raw = github.request("GET", f"/pulls/{number}")
    paths = [item["filename"] for item in github.paged(f"/pulls/{number}/files")]
    labels = [label["name"] for label in raw.get("labels", [])]
    return raw, PullRequest(raw["title"], raw.get("body") or "", labels, paths)


def is_exempt(raw: dict, labels: list[str]) -> bool:
    # Read through a default, as in upsert_comment: an author is not always sent.
    return LABEL_SKIP in labels or (raw.get("user") or {}).get("type") == "Bot" or raw.get("author_association") in EXEMPT_ASSOCIATIONS


def upsert_comment(github: GitHub, number: int, text: str) -> None:
    for comment in github.paged(f"/issues/{number}/comments"):
        if COMMENT_MARKER in (comment.get("body") or "") and (comment.get("user") or {}).get("type") == "Bot":
            if comment["body"] != text:
                github.request("PATCH", f"/issues/comments/{comment['id']}", {"body": text})
            return
    github.request("POST", f"/issues/{number}/comments", {"body": text})


def add_label(github: GitHub, number: int, labels: list[str], name: str) -> None:
    if name not in labels:
        github.request("POST", f"/issues/{number}/labels", {"labels": [name]})


def remove_label(github: GitHub, number: int, labels: list[str], name: str) -> None:
    if name not in labels:
        return
    try:
        github.request("DELETE", f"/issues/{number}/labels/{urllib.parse.quote(name)}")
    except urllib.error.HTTPError as error:
        if error.code != 404:
            raise


def update_labels(github: GitHub, number: int, labels: list[str], ready: bool) -> None:
    """Sets only the gate's own labels (needs info, needs review); the maintainers' status labels stay as they are."""
    if not ready:
        remove_label(github, number, labels, LABEL_NEEDS_REVIEW)
        add_label(github, number, labels, LABEL_NEEDS_INFO)
        return
    remove_label(github, number, labels, LABEL_NEEDS_INFO)
    if not any(label.startswith(STATUS_LABEL_PREFIX) and label != LABEL_NEEDS_INFO for label in labels):
        add_label(github, number, labels, LABEL_NEEDS_REVIEW)


def convert_to_draft(github: GitHub, node_id: str) -> None:
    query = "mutation($id: ID!) { convertPullRequestToDraft(input: {pullRequestId: $id}) { clientMutationId } }"
    try:
        answer = github.request("POST", "https://api.github.com/graphql", {"query": query, "variables": {"id": node_id}})
        # GraphQL reports a refusal in the body of a 200 answer.
        errors = (answer or {}).get("errors")
    except urllib.error.HTTPError as error:
        errors = error
    if errors:
        print(f"::warning::could not convert to draft: {errors}")


def write_summary(text: str) -> None:
    """Shows the text on the page of the check."""
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if path:
        with open(path, "a", encoding="utf-8") as summary:
            summary.write(text + "\n")


def run_gate(github: GitHub, number: int) -> bool:
    raw, pull_request = load_pull_request(github, number)
    if raw["state"] != "open":
        return True
    if is_exempt(raw, pull_request.labels):
        print(f"#{number}: exempt")
        return True
    is_draft = bool(raw.get("draft"))
    if is_draft and LABEL_NEEDS_INFO not in pull_request.labels:
        print(f"#{number}: draft, gate runs when it is marked ready for review")
        return True
    missing = check(pull_request)
    try:
        upsert_comment(github, number, render_comment(missing, is_draft))
        update_labels(github, number, pull_request.labels, ready=not missing)
        if missing and not is_draft:
            convert_to_draft(github, raw["node_id"])
    except urllib.error.HTTPError as error:
        if error.code != 403:
            raise
        print("The token is read-only: no comment and no label.")
        write_summary(render_comment(missing, is_draft))
    print(f"#{number}: {'ready' if not missing else 'missing ' + str(len(missing))}")
    for item in missing:
        print(f"  - {item}")
    return is_draft or not missing


def dry_run(github: GitHub, number: int) -> int:
    _, pull_request = load_pull_request(github, number)
    missing = check(pull_request)
    if not missing:
        print(f"#{number}: ready for review")
        return 0
    print(f"#{number}: not ready, missing:")
    for item in missing:
        print(f"- {item.replace('**', '')}")
    return 1


def dry_run_number(value: str, repository: str) -> int | None:
    """Read the PR number from the path, never from a review or comment fragment."""
    if re.fullmatch(r"#?[0-9]+", value):
        return int(value.removeprefix("#"))
    try:
        url = urllib.parse.urlsplit(value)
    except ValueError:
        return None
    if url.scheme != "https" or url.netloc.lower() != "github.com":
        return None
    match = re.fullmatch(rf"/{re.escape(repository)}/pull/([0-9]+)(?:/.*)?", url.path, re.IGNORECASE)
    return int(match[1]) if match else None


def main() -> int:
    repository = os.environ.get("GITHUB_REPOSITORY") or DEFAULT_REPOSITORY
    github = GitHub(repository, os.environ.get("GITHUB_TOKEN", ""))
    if len(sys.argv) > 1:
        number = dry_run_number(sys.argv[2], repository) if len(sys.argv) == 3 and sys.argv[1] == "--dry-run" else None
        if not number:
            print("usage: python3 .github/scripts/pr_gate.py --dry-run <PR number or URL>", file=sys.stderr)
            return 2
        return dry_run(github, number)
    if os.environ.get("GITHUB_ACTIONS") != "true":
        print("Writes to GitHub only run in CI. Locally use --dry-run <PR number>.", file=sys.stderr)
        return 2
    return 0 if run_gate(github, int(os.environ["PR_NUMBER"])) else 1


if __name__ == "__main__":
    sys.exit(main())

import unittest
import urllib.error
from pathlib import Path
from unittest.mock import ANY, patch

import pr_gate
from pr_gate import LABEL_NO_VISUAL, PullRequest, check, parse_sections

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]

GOOD_BODY = """## Summary

<!-- template hint -->
The connection bar no longer covers the title of a maximized remote window.

## Tests

Ran: `cargo test --workspace`, and a session against the local test server.
Not run: a real Windows host.
"""

ENGINE_FILE = "crates/engine/src/session.rs"
UI_FILE = "crates/ui/session/src/lib.rs"


def make(title="fix(session): the connection bar can be moved", body=GOOD_BODY, paths=(ENGINE_FILE,), labels=()):
    return PullRequest(title, body, list(labels), list(paths))


def missing_keys(pull_request):
    return [item.split("**")[1] for item in check(pull_request)]


@patch.dict("os.environ", GITHUB_REPOSITORY=pr_gate.DEFAULT_REPOSITORY)
class DryRunTests(unittest.TestCase):
    def test_uses_pull_number_even_when_the_link_ends_in_another_number(self):
        url = "https://github.com/SimplementJohn/RUSTY-RDC/pull/42"
        for value in ("42", "#42", url, url + "/", url + "#issuecomment-987", url + "/files?diff=split#r123"):
            with self.subTest(value=value), patch("sys.argv", ["pr_gate.py", "--dry-run", value]), patch.object(
                pr_gate, "dry_run", return_value=0
            ) as dry_run:
                self.assertEqual(pr_gate.main(), 0)
                dry_run.assert_called_once_with(ANY, 42)

    def test_rejects_unrelated_links_before_loading_a_pull_request(self):
        for value in ("typo42", "https://github.com/SimplementJohn/RUSTY-RDC/issues/42", "https://github.com/a/b/pull/42"):
            with self.subTest(value=value), patch("sys.argv", ["pr_gate.py", "--dry-run", value]), patch.object(
                pr_gate, "dry_run"
            ) as dry_run, patch("sys.stderr"):
                self.assertEqual(pr_gate.main(), 2)
                dry_run.assert_not_called()


class SectionTests(unittest.TestCase):
    def test_comments_do_not_count_as_content(self):
        sections = parse_sections("## Summary\n<!-- what and why -->\n## Tests\nNone")
        self.assertEqual(sections["summary"], "")
        self.assertEqual(sections["tests"], "None")

    def test_test_plan_counts_as_tests(self):
        self.assertEqual(check(make(body=GOOD_BODY.replace("## Tests", "## Test plan"))), [])

    def test_collapsed_sections_count(self):
        body = (
            "### Summary\n\nThe bar moves.\n\n---\n\n"
            "<details><summary><h3>Tests</h3></summary>\n\n### Windows 11\n- cargo test\n\n</details>\n"
        )
        sections = parse_sections(body)
        self.assertEqual(sections["summary"], "The bar moves.")
        self.assertEqual(sections["tests"], "### Windows 11\n- cargo test")

    def test_untouched_template_is_empty(self):
        template = (REPOSITORY_ROOT / ".github" / "pull_request_template.md").read_text(encoding="utf-8")
        self.assertEqual(missing_keys(make(body=template, paths=[UI_FILE])), ["Summary", "Tests", "Screenshot"])


class GateTests(unittest.TestCase):
    def test_good_pr_passes(self):
        self.assertEqual(check(make()), [])

    def test_a_feature_needs_nothing_more_than_a_fix(self):
        self.assertEqual(check(make(title="feat(launcher): remember the last tab")), [])

    def test_bad_title(self):
        self.assertEqual(missing_keys(make(title="Move the connection bar")), ["Title"])

    def test_an_empty_description_misses_every_section(self):
        self.assertEqual(missing_keys(make(body="")), ["Summary", "Tests"])

    def test_ui_change_needs_screenshot(self):
        self.assertEqual(missing_keys(make(paths=[UI_FILE])), ["Screenshot"])
        with_image = GOOD_BODY + "\n## Screenshot\n\n![bar](https://github.com/user-attachments/assets/abc)\n"
        self.assertEqual(check(make(body=with_image, paths=[UI_FILE])), [])

    def test_ui_change_without_visible_change(self):
        ticked = GOOD_BODY + "\n- [x] No visible change: only the cache key moved\n"
        self.assertEqual(check(make(body=ticked, paths=[UI_FILE])), [])
        self.assertEqual(check(make(paths=[UI_FILE], labels=[LABEL_NO_VISUAL])), [])

    def test_only_code_that_draws_needs_a_screenshot(self):
        for path in ("crates/engine/src/frame.rs", "crates/ui/launcher/Cargo.toml", "docs/a.md"):
            with self.subTest(path):
                self.assertEqual(check(make(paths=[path])), [])


class DocumentationTests(unittest.TestCase):
    """AGENTS.md and CONTRIBUTING.md repeat the gate's rules; they must name the same values."""

    def test_the_documents_match_the_gate(self):
        for name in ("AGENTS.md", "CONTRIBUTING.md"):
            text = (REPOSITORY_ROOT / name).read_text(encoding="utf-8")
            for value in (LABEL_NO_VISUAL, pr_gate.LABEL_SKIP, "`crates/ui/`", *pr_gate.REQUIRED_SECTIONS):
                with self.subTest(file=name, value=value):
                    self.assertIn(value, text)


class FakeGitHub:
    def __init__(self, responses=None):
        self.calls = []
        self.responses = responses or {}

    def request(self, method, path, payload=None):
        self.calls.append((method, path, payload))
        return self.responses.get(path)

    def paged(self, url):
        return self.responses.get(url, [])


class LabelTests(unittest.TestCase):
    def test_a_failing_gate_replaces_needs_review_with_needs_info(self):
        github = FakeGitHub()
        pr_gate.update_labels(github, 5, [pr_gate.LABEL_NEEDS_REVIEW], ready=False)
        self.assertEqual(
            github.calls,
            [
                ("DELETE", "/issues/5/labels/status%3A%20needs%20review", None),
                ("POST", "/issues/5/labels", {"labels": [pr_gate.LABEL_NEEDS_INFO]}),
            ],
        )

    def test_a_passing_gate_replaces_needs_info_with_needs_review(self):
        github = FakeGitHub()
        pr_gate.update_labels(github, 5, [pr_gate.LABEL_NEEDS_INFO], ready=True)
        self.assertEqual(
            github.calls,
            [
                ("DELETE", "/issues/5/labels/status%3A%20needs%20info", None),
                ("POST", "/issues/5/labels", {"labels": [pr_gate.LABEL_NEEDS_REVIEW]}),
            ],
        )


class AuthorTests(unittest.TestCase):
    COMMENTS = "/issues/7/comments"

    def comments(self, *comments):
        return FakeGitHub({self.COMMENTS: list(comments)})

    def test_a_comment_with_no_author_does_not_stop_the_search(self):
        github = self.comments({"id": 1, "body": f"> {pr_gate.COMMENT_MARKER}\nquoting the gate", "user": None})
        pr_gate.upsert_comment(github, 7, "fresh")
        self.assertEqual(github.calls, [("POST", self.COMMENTS, {"body": "fresh"})])

    def test_the_gate_still_edits_its_own_comment(self):
        github = self.comments({"id": 1, "body": f"{pr_gate.COMMENT_MARKER}\nold", "user": {"type": "Bot"}})
        pr_gate.upsert_comment(github, 7, "new")
        self.assertEqual(github.calls, [("PATCH", "/issues/comments/1", {"body": "new"})])

    def test_an_author_that_is_not_sent_is_not_exempt(self):
        self.assertFalse(pr_gate.is_exempt({"user": None, "author_association": "CONTRIBUTOR"}, []))

    def test_a_bot_author_is_still_exempt(self):
        self.assertTrue(pr_gate.is_exempt({"user": {"type": "Bot"}}, []))
        self.assertFalse(pr_gate.is_exempt({"user": {"type": "User"}}, []))


class RunTests(unittest.TestCase):
    """The whole gate for one pull request, against a fake API."""

    def gate(self, body, **changes):
        raw = {
            "state": "open", "title": "fix(session): a bar", "body": body, "node_id": "node",
            "author_association": "CONTRIBUTOR", "user": {"type": "User"}, "labels": [], "draft": False, **changes,
        }
        github = FakeGitHub({"/pulls/5": raw, "/pulls/5/files": [{"filename": ENGINE_FILE}]})
        with patch("builtins.print"):
            return pr_gate.run_gate(github, 5), [(method, path) for method, path, _ in github.calls[1:]]

    def test_an_incomplete_pr_fails_and_goes_back_to_draft(self):
        passed, calls = self.gate("")
        self.assertFalse(passed)
        self.assertEqual(
            calls,
            [("POST", "/issues/5/comments"), ("POST", "/issues/5/labels"), ("POST", "https://api.github.com/graphql")],
        )

    def test_a_complete_pr_passes(self):
        passed, calls = self.gate(GOOD_BODY)
        self.assertTrue(passed)
        self.assertEqual(calls, [("POST", "/issues/5/comments"), ("POST", "/issues/5/labels")])

    def test_fresh_drafts_bots_and_maintainers_are_left_alone(self):
        for changes in ({"draft": True}, {"user": {"type": "Bot"}}, {"author_association": "OWNER"}):
            with self.subTest(changes):
                self.assertEqual(self.gate("", **changes), (True, []))

    def test_a_read_only_token_still_gives_the_result(self):
        refused = urllib.error.HTTPError("", 403, "Resource not accessible by integration", {}, None)
        for body, expected in ((GOOD_BODY, True), ("", False)):
            with self.subTest(expected=expected), patch("pr_gate.upsert_comment", side_effect=refused):
                with patch("pr_gate.write_summary") as summary:
                    passed, _ = self.gate(body)
                self.assertEqual(passed, expected)
                self.assertIn("PR gate", summary.call_args.args[0])

    def test_a_refused_draft_conversion_is_reported(self):
        github = FakeGitHub({"https://api.github.com/graphql": {"errors": [{"message": "not accessible"}]}})
        with patch("builtins.print") as printed:
            pr_gate.convert_to_draft(github, "node")
        self.assertIn("not accessible", printed.call_args.args[0])


class CommentTests(unittest.TestCase):
    def test_passing_draft_is_told_to_mark_ready(self):
        self.assertIn("mark the PR ready for review", pr_gate.render_comment([], is_draft=True))
        self.assertIn("a maintainer will take a look", pr_gate.render_comment([]))


if __name__ == "__main__":
    unittest.main()

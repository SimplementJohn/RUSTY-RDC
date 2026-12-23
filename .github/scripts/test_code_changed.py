import unittest

from code_changed import needs_tests


class NeedsTestsTests(unittest.TestCase):
    def test_docs_and_gate_changes_skip_the_tests(self):
        paths = [
            "docs/decisions/0001-gpui-instead-of-win32-controls.md",
            "AGENTS.md",
            "README.md",
            "NOTICE",
            "deny.toml",
            "scripts/window-shot.ps1",
            ".github/licenses/MIT.txt",
            ".github/scripts/pr_gate.py",
            ".github/workflows/build.yml",
        ]
        self.assertFalse(needs_tests(paths))

    def test_any_code_path_runs_the_tests(self):
        for path in (
            "crates/ui/launcher/src/lib.rs",
            "crates/rdpfile/tests/fixtures/all-keys.rdp",
            "crates/app/README.md",
            "Cargo.lock",
            "rust-toolchain.toml",
            ".cargo/config.toml",
            ".gitattributes",
            ".github/workflows/test.yml",
            ".github/scripts/code_changed.py",
        ):
            with self.subTest(path):
                self.assertTrue(needs_tests(["docs/a.md", path]))

    def test_a_file_moved_out_of_the_code_runs_the_tests(self):
        # The workflow lists a rename's old path next to its new one.
        self.assertTrue(needs_tests(["docs/foo.rs", "crates/x/src/foo.rs"]))

    def test_an_empty_list_runs_the_tests(self):
        self.assertTrue(needs_tests([]))
        self.assertTrue(needs_tests(["", "  "]))


if __name__ == "__main__":
    unittest.main()

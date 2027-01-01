import json
import tempfile
import unittest
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from rusty_files import OURS, request, scanned, updated, urls, version_of

NEW = {"x64": ("c" * 64, 30), "arm64": ("d" * 64, 40)}


def entry(version="0.19.0"):
    def file(arch, digit, size):
        return {"url": f"{OURS}/releases/download/v{version}/rusty-rdc-{version}-addon-{arch}.zip", "sha256": digit * 64, "size": size}

    pictures = f"https://pictures.example/v{version}"
    return {
        "id": "rusty-rdc",
        "version": version,
        "files": {"x64": file("x64", "a", 10), "arm64": file("arm64", "b", 20)},
        "icon": f"{pictures}/icon.png",
        "description": "Opens .rdp files. Since 0.19.0.",
        "screenshots": [f"{pictures}/one.png"],
    }


def listed(*entries):
    return json.dumps({"version": 1, "addons": list(entries)}, indent=2) + "\n"


# The same version and size as ours: neither may change.
BEFORE = {"id": "before", "version": "0.19.0", "size": 10}
AFTER = {"id": "after", "version": "0.19.0", "size": 20}


class EntryTests(unittest.TestCase):
    def test_only_our_entry_changes(self):
        result = json.loads(updated(listed(BEFORE, entry(), AFTER), "0.20.0", NEW))["addons"]
        self.assertEqual([result[0], result[2]], [BEFORE, AFTER])
        self.assertEqual(result[1]["version"], "0.20.0")
        self.assertEqual(result[1]["files"]["arm64"]["sha256"], "d" * 64)
        self.assertEqual(result[1]["files"]["x64"]["size"], 30)
        self.assertIn("/v0.20.0/", result[1]["screenshots"][0])
        self.assertEqual(result[1]["description"], entry()["description"])

    def test_the_other_lines_stay_as_they_are(self):
        before = listed(BEFORE, entry())
        after = updated(before, "0.20.0", NEW)
        self.assertEqual(len(before.splitlines()), len(after.splitlines()))
        changed = [a for a, b in zip(before.splitlines(), after.splitlines()) if a != b]
        self.assertEqual(len(changed), 9)

    def test_versions_sort_as_numbers(self):
        updated(listed(entry("0.9.0")), "0.10.0", NEW)
        for old in ("0.19.0", "0.18.9"):
            with self.assertRaises(SystemExit):
                updated(listed(entry()), old, NEW)

    def test_nothing_before_the_first_request_is_accepted(self):
        with self.assertRaises(SystemExit):
            updated(listed(BEFORE), "0.20.0", NEW)

    def test_only_a_release_has_a_version(self):
        self.assertEqual(version_of("v0.20.0"), "0.20.0")
        for tag in ("v0.20.0-rc.1", "0.20.0", "main", "v0.20.0\n"):
            with self.assertRaises(SystemExit):
                version_of(tag)

    def test_every_address_is_checked(self):
        self.assertEqual(len(urls(listed(entry()))), 4)


class RequestTests(unittest.TestCase):
    def test_the_link_has_the_title_they_want_and_no_ticked_box(self):
        title, issue = request("v0.20.0", "https://build.example/1")
        self.assertEqual(title, "RUSTY-RDC in the add-on list is 0.20.0")
        link = next(part for part in issue.split("(") if "/compare/" in part).split(")**")[0]
        address = urlsplit(link)
        query = parse_qs(address.query)
        self.assertTrue(address.path.endswith("main...SimplementJohn:rustyfiles:rusty-rdc-0.20.0"))
        self.assertEqual(query["title"], [title])
        self.assertIn("- [ ] Open", query["body"][0])
        self.assertNotIn("[x]", query["body"][0])
        self.assertLess(len(link), 8000)
        self.assertIn("- [ ] VirusTotal", query["body"][0])
        self.assertIn("1. Upload [the x64 zip]", issue)

    def scan(self, **stats):
        everything = {"malicious": 0, "suspicious": 0, "undetected": 0, "harmless": 0, "timeout": 3, **stats}
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "scan.json"
            path.write_text(json.dumps({"sha256": "e" * 64, "stats": everything}))
            return scanned(path)

    def body(self, scan):
        issue = request("v0.20.0", "https://build.example/1", scan)[1]
        link = next(part for part in issue.split("(") if "/compare/" in part).split(")**")[0]
        return issue, parse_qs(urlsplit(link).query)["body"][0]

    def test_a_clean_scan_is_in_the_request(self):
        issue, body = self.body(self.scan(undetected=54))
        self.assertIn("- VirusTotal has [0 alerts out of 54](https://www.virustotal.com/gui/file/" + "e" * 64, body)
        self.assertNotIn("[ ] VirusTotal", body)
        self.assertIn("Nothing to do for VirusTotal", issue)

    def test_an_alert_is_never_called_clean(self):
        for stats in ({"malicious": 1, "undetected": 53}, {"suspicious": 1, "undetected": 53}):
            issue, body = self.body(self.scan(**stats))
            self.assertIn("**VirusTotal has 1 alerts out of 54**", issue)
            self.assertIn("- [ ] VirusTotal", body)
            self.assertNotIn("0 alerts", body)

    def test_no_answer_is_not_a_clean_scan(self):
        self.assertIsNone(self.scan())
        self.assertIsNone(scanned("nowhere/scan.json"))


if __name__ == "__main__":
    unittest.main()

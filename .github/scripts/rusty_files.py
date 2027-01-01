"""Puts a release in the add-on list of Rusty Files, for rusty-files.yml. Rules: docs/addons.md in gelenmedya/rustyfiles.

    rusty_files.py entry <addons.json> <tag> <folder of the zips>    changes our entry in the file
    rusty_files.py urls <addons.json>                                 the addresses that our entry names
    rusty_files.py request <tag> <link of the build>                  the text of the issue, with the link that sends
"""
import hashlib
import json
import re
import sys
from pathlib import Path
from urllib.parse import quote

ID = "rusty-rdc"
OURS = "https://github.com/SimplementJohn/RUSTY-RDC"
THEIRS = "https://github.com/gelenmedya/rustyfiles"
VERSION = re.compile(r"\d+\.\d+\.\d+")


def version_of(tag):
    version = tag.removeprefix("v")
    if not tag.startswith("v") or not VERSION.fullmatch(version):
        raise SystemExit(f"{tag!r} is not the tag of a release")
    return version


def numbers(version):
    return [int(part) for part in version.split(".")]


def our_entry(text):
    entries = [entry for entry in json.loads(text)["addons"] if entry["id"] == ID]
    if len(entries) != 1:
        raise SystemExit("RUSTY-RDC is not in the add-on list yet: its first request has to be accepted before an update")
    return entries[0]


def updated(text, version, files):
    """The list with our entry at `version`. Every other byte stays, so that the request shows only our lines."""
    entry = our_entry(text)
    old = entry["version"]
    if numbers(version) <= numbers(old):
        raise SystemExit(f"the add-on list already has {old}")

    start = text.index(f'"id": "{ID}"')
    end = text.find('"id": "', start + 1)
    end = len(text) if end < 0 else end
    ours = text[start:end]
    changes = [
        (f'"version": "{old}"', f'"version": "{version}"'),
        (f"/v{old}/", f"/v{version}/"),
        (f"{ID}-{old}-addon-", f"{ID}-{version}-addon-"),
    ]
    for arch, (sha256, size) in files.items():
        changes.append((entry["files"][arch]["sha256"], sha256))
        changes.append((f'"size": {entry["files"][arch]["size"]}', f'"size": {size}'))
    for before, after in changes:
        if before not in ours:
            raise SystemExit(f"our entry does not have {before!r} any more")
        ours = ours.replace(before, after)
    result = text[:start] + ours + text[end:]

    others = lambda source: [item for item in json.loads(source)["addons"] if item["id"] != ID]
    new = our_entry(result)
    assert others(result) == others(text)
    assert new["version"] == version and old not in json.dumps([new["files"], new["icon"], new["screenshots"]])
    for arch, (sha256, size) in files.items():
        zip_url = f"{OURS}/releases/download/v{version}/{ID}-{version}-addon-{arch}.zip"
        assert new["files"][arch] == {"url": zip_url, "sha256": sha256, "size": size}
    return result


def zips(folder, version):
    found = {}
    for arch in ("x64", "arm64"):
        data = (Path(folder) / f"{ID}-{version}-addon-{arch}.zip").read_bytes()
        found[arch] = (hashlib.sha256(data).hexdigest(), len(data))
    return found


def urls(text):
    entry = our_entry(text)
    return [file["url"] for file in entry["files"].values()] + [entry["icon"], *entry["screenshots"]]


def request(tag, build):
    """What only a person can say is a box to tick, never a claim."""
    version = version_of(tag)
    title = f"RUSTY-RDC in the add-on list is {version}"
    body = f"""RUSTY-RDC {version}: [what changed]({OURS}/releases/tag/{tag}).

Only our entry changes: the version, the two zips with their SHA-256 and size, and the tag of the pictures.

**Checked by our workflow** ([run]({build}))

- Both zips come from the build of the tag: SHA256SUMS and the attestation of GitHub match.
- Every address of the entry answers.
- The program in the x64 zip has the version {version}.
- `cargo test -p rf-app --lib addons` passes with this entry in the list.

**Tried by hand, on Windows 11 x64** (ticked only if done)

- [ ] Update from the version before, in rustyfiles' window
- [ ] Open
- [ ] Remove
- [ ] VirusTotal has a clean result for the x64 zip

Not tried: Windows 10, an ARM64 PC.
"""
    link = f"{THEIRS}/compare/main...SimplementJohn:rustyfiles:{branch(tag)}?expand=1&title={quote(title)}&body={quote(body)}"
    issue = f"""The update to {version} for the add-on list of Rusty Files is ready and checked.

1. Upload [the x64 zip]({OURS}/releases/download/{tag}/{ID}-{version}-addon-x64.zip) to [VirusTotal](https://www.virustotal.com/gui/home/upload).
2. **[Open the filled-in request]({link})**, tick what you really tried, add the VirusTotal link, then click "Create pull request".
3. Close this issue.
"""
    return title, issue


def branch(tag):
    return f"{ID}-{version_of(tag)}"


def main(arguments):
    match arguments:
        case ["entry", path, tag, folder]:
            version = version_of(tag)
            text = Path(path).read_bytes().decode()
            Path(path).write_bytes(updated(text, version, zips(folder, version)).encode())
        case ["urls", path]:
            print("\n".join(urls(Path(path).read_bytes().decode())))
        case ["request", tag, build]:
            print(request(tag, build)[1])
        case _:
            raise SystemExit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])

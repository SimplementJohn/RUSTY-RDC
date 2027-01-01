# Contributing to RUSTY-RDC

Contributions are welcome, in English, written by hand or with AI agents. You answer for what you send: read it, run it, and say what you did not test.

## Before you start

1. Read [GUARDRAILS.md](GUARDRAILS.md): where the app must match `mstsc`, and the rules for certificates and passwords.
2. Check "Out of scope" in [ROADMAP.md](ROADMAP.md), and search the open issues and pull requests.
3. For a large feature, open an issue first, so that nobody works for nothing. A small feature or a fix needs none.
4. Look at the [decisions](docs/decisions/README.md) for the part you touch.

The build is described in the [README](README.md#build-from-source). The everyday commands and the map of the code are in [AGENTS.md](AGENTS.md).

## Pull requests

- One topic per pull request. No unrelated refactoring or formatting.
- Title: `type(scope): message`. The type is one of `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `chore`, `ci`, `build`; the scope is lowercase, often a crate.
- The title becomes the squash commit and a line of the release notes. Write it as a user would read it: `fix(session): the connection bar no longer covers a maximized window`.
- **No real data**, also in screenshots: no host names, addresses, user names or `.rdp` files of yours. Use `--demo`.
- Rebase on `main` rather than merging it in.

## When a PR is ready for review

The `PR gate` check reads the pull requests of contributors once they are not drafts. If something is missing, the check fails, and its page lists what to add. Edit the description or push, and it runs again. The rules:

| Gate | Rule |
|---|---|
| Title | `type(scope): message` |
| Summary | What changes and why. Link the issue if there is one |
| Tests | What you ran and what you could not run, e.g. a session with a real host |
| Screenshot | A change under `crates/ui/` in a `src/` folder shows the changed area with demo data, or ticks "No visible change" and says why |

You can run it yourself with `python .github/scripts/pr_gate.py --dry-run <PR number>`. Only maintainers set `gate: no visual` and `gate: skip`.

A draft runs no Rust jobs in CI. They start when you mark it ready.

## Labels

| Label | Meaning |
|---|---|
| `status: needs info` | The PR gate waits for the author |
| `status: needs review` | The PR passed the gate and waits for a maintainer |
| `gate: no visual`, `gate: skip` | Maintainers only: no screenshot needed, no gate at all |
| `stale` | The PR has waited on its author for 14 days: a conflict, a failing check or requested changes. It is closed 14 days later unless the author pushes or comments |
| `closed: stale` | Closed for that reason. It can be reopened any time |
| `keep open` | The stale check leaves this PR alone |
| `dependencies` | An update by Dependabot |

## Dependencies

A new crate comes from crates.io and has a license from the `allow` list of [deny.toml](deny.toml). `rf-glass` is the one exception, see [ADR 0024](docs/decisions/0024-add-on-of-rusty-files.md). The Dependencies workflow checks this and the known vulnerabilities.

It also fails when a crate has no license text for `THIRD_PARTY_LICENSES`. In that case add the text to `.github/licenses/`. `python .github/scripts/third_party_licenses.py --check` names the crate.

GPUI and IronRDP are pinned to exact versions. Update them alone in a pull request, with a look at every window and a session with a real host.

## Release (maintainers)

1. Set the version in the root `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and merge that as `chore(release): 0.2.0`. Lines that start with `- ` in the commit body become the highlights of the release.
2. Tag that commit `v0.2.0` and push the tag. A tag with a dash, such as `v0.2.0-rc.1`, gives a pre-release.
3. The Build workflow builds both `.exe` files and publishes them with notes, licenses, checksums and attestations. If a build fails, nothing is published.
4. Once RUSTY-RDC is in the add-on list of Rusty Files, `rusty-files.yml` prepares the request for the new version and opens an issue here. It also scans the x64 zip with VirusTotal, when the environment `rusty-files` has the secret `VIRUSTOTAL_API_KEY`. Follow the link of the issue, tick what you tried, and send it. To run it again: `gh workflow run rusty-files.yml -f tag=v0.2.0`.

After the first stable release, a nightly pre-release is published for every day with changes on `main`.

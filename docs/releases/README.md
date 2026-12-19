# Version history

What the repository and its GitHub page show for each version number, checked on 2026-12-06 (the 0.9.0 row was added with its release candidate) against the
tags (local and remote), the release pages and assets, the `version` field's history in
`pc-ver/Cargo.toml` and [the changelog](../../CHANGELOG.md). A tag without a release page is a source
revision only: nothing was published to download.

| Version | Version set | Tag on GitHub | Release page (UTC) | Desktop bundles | Notes |
|---|---|---|---|---|---|
| 0.1.0 | 2026-11-02 | yes | 2026-11-03 | no | [notes](v0.1.0.md) |
| 0.4.0 | 2026-11-05 | yes | 2026-11-05 | no | [notes](v0.4.0.md) |
| 0.4.3 | 2026-11-05 | yes | 2026-11-05 | no | [notes](v0.4.3.md) |
| 0.5.0 | 2026-11-07 | yes | 2026-11-07 | no | [notes](v0.5.0.md) |
| 0.5.1 | 2026-11-07 | yes | 2026-11-07 | no | [notes](v0.5.1.md) |
| 0.5.2 | 2026-11-08 | yes | 2026-11-09 | no | [notes](v0.5.2.md) |
| 0.5.3 | 2026-11-10 | yes | 2026-11-10 | yes | [notes](v0.5.3.md) |
| 0.6.0 | 2026-11-16 | yes | none | no | [notes](v0.6.0.md) |
| 0.7.0 | 2026-11-17 | yes | none | no | [notes](v0.7.0.md) |
| 0.7.1 | 2026-11-17 | yes | 2026-11-18 | yes | [notes](v0.7.1.md) |
| 0.8.0 | 2026-11-18 | no | none | no | [draft](v0.8.0.md), never published; shipped in 0.8.4 |
| 0.8.4 | 2026-11-27 | yes | 2026-11-29 | yes (with `SHA256SUMS`) | [notes](v0.8.4.md) |
| 0.8.6 | 2026-12-05 | yes | 2026-12-05 | yes (checksums in the notes) | [notes](v0.8.6.md) |
| 0.9.0 | 2026-12-06 | yes | 2026-12-07 | yes | [notes](v0.9.0.md) |
| 0.10.0 | 2026-12-10 | yes | 2026-12-11 | yes | [notes](v0.10.0.md) |
| 0.10.1 | 2026-12-11 | yes | 2026-12-11 | yes | [notes](v0.10.1.md) |
| 0.11.0 | 2026-12-15 | no (release candidate) | none | no | [notes](v0.11.0.md) |
| 1.0.0 | 2026-12-19 | no (release candidate) | none | no | [notes](v1.0.0.md) |

## Gaps

- **0.2.x, 0.3.x, 0.4.1, 0.4.2, 0.8.1 to 0.8.3.** The version field never held these numbers in the
  repository's history, and there are no tags, release pages or changelog entries for them. Why the numbers
  were skipped is not recorded.
- **0.8.5.** Skipped: the release after 0.8.4 is numbered 0.8.6.
- **0.0.1** is the number the workspace started with (2026-10-17). It was not tagged.
- **0.6.0 and 0.7.0.** Tags, changelog entries and notes exist; there is no release page, and the reason is
  not recorded.
- **0.8.0.** A local tag was made on 2026-11-22 and never pushed. The changelog has no 0.8.0 entry: its
  work is listed under 0.8.4.

No tag or release page is created after the fact to fill a gap.

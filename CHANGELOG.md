# Changelog

## Unreleased

### Added

- ship changelog.Debian.gz in .deb payload (2026-12-20, `f684eac`)
- add .deb packaging for the SigmaOS Debian overlay (2026-12-20, `5c12772`)
- add Debian apt-file flags (-i, -l, --json, show) and AAA CLI integration tests (2026-12-17, `0491e6f`)
- Add glob search, index merge, and Contents dir loading (2026-12-09, `801cbb2`)
- real apt-file CLI — search/owners/files/list over Contents index (2026-12-04, `33dc5ae`)

### Fixed

- strip ELF payload and repair changelog test (2026-12-20, `2005c1c`)
- reference common-licenses/GPL-3 in copyright (2026-12-20, `b5ceb78`)
- --help prints usage to stdout and exits 0 (2026-12-14, `92eb466`)

### Changed

- Refresh AI-AGENT-STATUS.md (2026-12-09, `60a86b3`)
- apt-file: parse the real Contents index format (2026-12-09, `a2b0569`)
- Remove wiki staging files (docs live in GitHub Wiki) (2026-11-21, `02b3776`)

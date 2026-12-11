# Changelog

All notable changes to this project will be documented in this file. See [conventional commits](https://www.conventionalcommits.org/) for commit guidelines.

---
## [0.4.0](https://github.com/MrEhbr/resh/compare/v0.3.0..v0.4.0) - 2026-12-11

### Features

- **(tui)** list the session resh runs in, tagged current - ([fdf1981](https://github.com/MrEhbr/resh/commit/fdf19819a1a27d836ccf6782d822b545b018c7e0)) `+26 / -30 across 4 file(s)` - Aleksei Burmistrov
- order running sessions by zoxide rank - ([9accad6](https://github.com/MrEhbr/resh/commit/9accad6c269cff8a4ba55fdc3a037e94ed0faa29)) `+27 / -2 across 2 file(s)` - Aleksei Burmistrov
- switch back to the previous session with resh last - ([f04034e](https://github.com/MrEhbr/resh/commit/f04034ebba5863cc99af168e0cb393f7f3a7c5f6)) `+187 / -7 across 7 file(s)` - Aleksei Burmistrov

### Statistics

- 3 commit(s) contributed to the release.
- 0 day(s) between first and last commit.
- 3 commit(s) parsed as conventional.
- Diff totals: +240 / -39 across 13 file change(s) (sum across commits, may double-count files touched in multiple commits).
- 2 day(s) since the previous release.

## [0.3.0](https://github.com/MrEhbr/resh/compare/v0.2.2..v0.3.0) - 2026-12-09

### Features

- list, open and create sessions on other Rex hosts - ([f21b7a3](https://github.com/MrEhbr/resh/commit/f21b7a381e79e00d437c6dbc15b922dacd98125f)) `+701 / -117 across 21 file(s)` - Aleksei Burmistrov

### Performance

- **(rex)** capture a pane in one rex do - ([411c41e](https://github.com/MrEhbr/resh/commit/411c41ec47d6160d0f0853b22ee3fbd680af782b)) `+73 / -148 across 4 file(s)` - Aleksei Burmistrov
- **(tui)** list hosts in the background so the picker opens at once - ([a5258ad](https://github.com/MrEhbr/resh/commit/a5258add1d277d9969ecba1ac28c5c89e688b983)) `+146 / -63 across 6 file(s)` - Aleksei Burmistrov
- **(tui)** capture host session previews in the background - ([52f93bf](https://github.com/MrEhbr/resh/commit/52f93bf409594afc00c4adf33db141ddbe531672)) `+149 / -25 across 5 file(s)` - Aleksei Burmistrov

### Refactoring

- **(tui)** send picker events through an EventHandler and a Runner - ([a294b76](https://github.com/MrEhbr/resh/commit/a294b76ebf581e0a76df8888304da98ae0b56000)) `+284 / -171 across 9 file(s)` - Aleksei Burmistrov

### Statistics

- 5 commit(s) contributed to the release.
- 0 day(s) between first and last commit.
- 5 commit(s) parsed as conventional.
- Diff totals: +1353 / -524 across 45 file change(s) (sum across commits, may double-count files touched in multiple commits).
- 1 day(s) since the previous release.

## [0.2.2](https://github.com/MrEhbr/resh/compare/v0.2.1..v0.2.2) - 2026-12-08

### Performance

- **(tui)** run folder and command previews once per picker - ([ac3355f](https://github.com/MrEhbr/resh/commit/ac3355f5eb4ccba76d554bff4574a83d4456efa6)) `+87 / -26 across 8 file(s)` - Aleksei Burmistrov

### Statistics

- 1 commit(s) contributed to the release.
- 0 day(s) between first and last commit.
- 1 commit(s) parsed as conventional.
- Diff totals: +87 / -26 across 8 file change(s) (sum across commits, may double-count files touched in multiple commits).

## [0.2.1](https://github.com/MrEhbr/resh/compare/v0.2.0..v0.2.1) - 2026-12-08

### Miscellaneous Chores

- **(deps)** bump the actions group across 1 directory with 2 updates (#1) - ([6699509](https://github.com/MrEhbr/resh/commit/66995091c23e661113f5c4a617a283c6c0e93b3f)) `+2 / -2 across 2 file(s)` - dependabot[bot]
- **(release)** publish one checksums.txt instead of per-archive files - ([b84a7ee](https://github.com/MrEhbr/resh/commit/b84a7eec105b76eb3abe97ef1e4aa3015834fb97)) `+1 / -1 across 1 file(s)` - Aleksei Burmistrov

### Statistics

- 2 commit(s) contributed to the release.
- 0 day(s) between first and last commit.
- 2 commit(s) parsed as conventional.
- Diff totals: +3 / -3 across 3 file change(s) (sum across commits, may double-count files touched in multiple commits).

## [0.2.0](https://github.com/MrEhbr/resh/compare/v0.1.0..v0.2.0) - 2026-12-08

### Features

- **(logging)** log timings, state changes and failures - ([700e421](https://github.com/MrEhbr/resh/commit/700e421dc39c80b5f5a75b49f695252f98b09fe6)) `+107 / -22 across 21 file(s)` - Aleksei Burmistrov
- open the picker or list on one source with --source - ([f6ad334](https://github.com/MrEhbr/resh/commit/f6ad334dd4b69d36b2dcd4a34be4204f5a830c39)) `+100 / -64 across 10 file(s)` - Aleksei Burmistrov

### Miscellaneous Chores

- **(deps)** group Cargo updates into one Dependabot PR - ([14912be](https://github.com/MrEhbr/resh/commit/14912be95ea8e628cc7a17f02515f1ea2fa02e9b)) `+10 / -3 across 1 file(s)` - Aleksei Burmistrov

### Statistics

- 3 commit(s) contributed to the release.
- 0 day(s) between first and last commit.
- 3 commit(s) parsed as conventional.
- Diff totals: +217 / -89 across 32 file change(s) (sum across commits, may double-count files touched in multiple commits).
- 1 day(s) since the previous release.

## [0.1.0] - 2026-12-07

### Features

- initial release - ([3a9dd2a](https://github.com/MrEhbr/resh/commit/3a9dd2a497d4d02af41d1b8c3880e05de381a54c)) `+12134 / -0 across 80 file(s)` - Aleksei Burmistrov

### Statistics

- 1 commit(s) contributed to the release.
- 0 day(s) between first and last commit.
- 1 commit(s) parsed as conventional.
- Diff totals: +12134 / -0 across 80 file change(s) (sum across commits, may double-count files touched in multiple commits).



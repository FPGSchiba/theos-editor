# Changelog

Every release of the editor and its tools, written by git-cliff from the Conventional Commits on
`main` (see `docs/release.md`).

## [0.1.0-rc.2] - 2026-12-08

### Features

- **gate:** foundation and gate (P00) ([#7](https://github.com/FPGSchiba/theos-editor/pull/7))
- **editor:** editor shell and Codex (P11) ([#67](https://github.com/FPGSchiba/theos-editor/pull/67))
- **ui:** window chrome (P51) ([#77](https://github.com/FPGSchiba/theos-editor/pull/77))
- **ui:** start and settings (P14) ([#89](https://github.com/FPGSchiba/theos-editor/pull/89))
- **ui:** manuscript editor (P12) ([#91](https://github.com/FPGSchiba/theos-editor/pull/91))
- **release:** releases and the check action (P49) ([#121](https://github.com/FPGSchiba/theos-editor/pull/121))

### Fixes

- **mcp:** macos ci, resolved temp roots and test-only menu imports (P14) ([#103](https://github.com/FPGSchiba/theos-editor/pull/103))
- **generators:** create the target tmp folder before a test uses it (P09) ([#135](https://github.com/FPGSchiba/theos-editor/pull/135))

### Documentation

- **docs:** license the editor under MIT (docs) ([#50](https://github.com/FPGSchiba/theos-editor/pull/50))


## [0.1.0-rc.1] - 2026-12-04

### Features

- **gate:** foundation and gate (P00) ([#7](https://github.com/FPGSchiba/theos-editor/pull/7))
- **content:** records and grammars (P02) ([#17](https://github.com/FPGSchiba/theos-editor/pull/17))
- **content:** kinds, index, search, lenses (P03) ([#20](https://github.com/FPGSchiba/theos-editor/pull/20))
- **content:** validation, lore rules, ledger, formalism mirror (P04) ([#28](https://github.com/FPGSchiba/theos-editor/pull/28))
- **studio:** command layer and repo lock (P06) ([#39](https://github.com/FPGSchiba/theos-editor/pull/39))
- **cli:** command line and hook (P05) ([#42](https://github.com/FPGSchiba/theos-editor/pull/42))
- **generators:** map format and terrain generator (P08) ([#44](https://github.com/FPGSchiba/theos-editor/pull/44))
- **mcp:** the read tools over MCP (P48) ([#61](https://github.com/FPGSchiba/theos-editor/pull/61))
- **vcs:** git read (P46) ([#62](https://github.com/FPGSchiba/theos-editor/pull/62))
- **editor:** editor shell and Codex (P11) ([#67](https://github.com/FPGSchiba/theos-editor/pull/67))
- **generators:** interiors (P34) ([#69](https://github.com/FPGSchiba/theos-editor/pull/69))
- **vcs:** git write (P47) ([#76](https://github.com/FPGSchiba/theos-editor/pull/76))
- **ui:** window chrome (P51) ([#77](https://github.com/FPGSchiba/theos-editor/pull/77))
- **generators:** settlements and child maps (P29) ([#79](https://github.com/FPGSchiba/theos-editor/pull/79))
- **studio:** agent sessions, review, mcp propose (P07) ([#90](https://github.com/FPGSchiba/theos-editor/pull/90))
- **ui:** start and settings (P14) ([#89](https://github.com/FPGSchiba/theos-editor/pull/89))
- **ui:** manuscript editor (P12) ([#91](https://github.com/FPGSchiba/theos-editor/pull/91))
- **generators:** floor frame and places (P31) ([#95](https://github.com/FPGSchiba/theos-editor/pull/95))
- **xtask:** pr watch (P53) ([#106](https://github.com/FPGSchiba/theos-editor/pull/106))
- **generators:** levels in the generator (P30) ([#107](https://github.com/FPGSchiba/theos-editor/pull/107))
- **release:** releases and the check action (P49) ([#121](https://github.com/FPGSchiba/theos-editor/pull/121))

### Fixes

- Add jetbrains .idea to gitignore
- **xtask:** keep fixture builds out of a shared target dir (gate) ([#14](https://github.com/FPGSchiba/theos-editor/pull/14))
- **ui:** dim dropped notes with textDim instead of opacity (P10) ([#57](https://github.com/FPGSchiba/theos-editor/pull/57))
- **mcp:** macos ci, resolved temp roots and test-only menu imports (P14) ([#103](https://github.com/FPGSchiba/theos-editor/pull/103))

### Documentation

- handoff package for the content editor build
- add contribution guide, release pipeline and HTML UI references
- add macOS to the supported platforms and the release pipeline
- run every phase in its own worktree from the spec on
- **spec:** content layout and templates (P01)
- **spec:** link the P01 spec PR in the build status
- **spec:** add the prose editor research spec (P10)
- **spec:** link the P10 spec pull request in the status (P10)
- **docs:** plan for content layout and templates (P01)
- **spec:** add the phase spec for foundation and gate
- **spec:** cover the P01 and P10 needs in the P00 spec
- **docs:** set P01 to pr-open with its build PR
- use existing tools before building our own (docs) ([#8](https://github.com/FPGSchiba/theos-editor/pull/8))
- **spec:** read code through the compiler and real parsers (P00) ([#9](https://github.com/FPGSchiba/theos-editor/pull/9))
- **spec:** keep the clippy guard lints at deny (P00) ([#10](https://github.com/FPGSchiba/theos-editor/pull/10))
- **ui:** prose editor research (P10) ([#11](https://github.com/FPGSchiba/theos-editor/pull/11))
- **docs:** set P01 and P10 to done ([#12](https://github.com/FPGSchiba/theos-editor/pull/12))
- **spec:** take in the rules the P00 build settled (P00) ([#13](https://github.com/FPGSchiba/theos-editor/pull/13))
- **spec:** records and grammars (P02) ([#16](https://github.com/FPGSchiba/theos-editor/pull/16))
- **docs:** comments on text sections (docs) ([#15](https://github.com/FPGSchiba/theos-editor/pull/15))
- **spec:** kinds, index, search, lenses (P03) ([#18](https://github.com/FPGSchiba/theos-editor/pull/18))
- **spec:** world atlas, quests and art from lore (docs) ([#19](https://github.com/FPGSchiba/theos-editor/pull/19))
- **spec:** validation, lore rules, ledger, formalism mirror (P04) ([#21](https://github.com/FPGSchiba/theos-editor/pull/21))
- **spec:** content layout for world and art kinds (P20) ([#22](https://github.com/FPGSchiba/theos-editor/pull/22))
- **docs:** plan and status of content layout for world and art kinds (P20) ([#25](https://github.com/FPGSchiba/theos-editor/pull/25))
- **spec:** map generator in Rust (docs) ([#24](https://github.com/FPGSchiba/theos-editor/pull/24))
- **docs:** set P20 to done (docs) ([#26](https://github.com/FPGSchiba/theos-editor/pull/26))
- **spec:** map format and terrain generator (P08) ([#27](https://github.com/FPGSchiba/theos-editor/pull/27))
- **generators:** map generation research for the ten bands (docs) ([#29](https://github.com/FPGSchiba/theos-editor/pull/29))
- **spec:** align the P02, P03 and P04 specs with the build (docs) ([#30](https://github.com/FPGSchiba/theos-editor/pull/30))
- **spec:** map generation research into P08 and the umbrella (docs) ([#31](https://github.com/FPGSchiba/theos-editor/pull/31))
- **spec:** split P06 into command layer, git read and git write (docs) ([#33](https://github.com/FPGSchiba/theos-editor/pull/33))
- **spec:** split P05 into CLI and hook, MCP read and releases (docs) ([#34](https://github.com/FPGSchiba/theos-editor/pull/34))
- **spec:** command line and hook (P05) ([#35](https://github.com/FPGSchiba/theos-editor/pull/35))
- **spec:** command layer and repo lock (P06) ([#36](https://github.com/FPGSchiba/theos-editor/pull/36))
- **spec:** leaner CI (P50) ([#45](https://github.com/FPGSchiba/theos-editor/pull/45))
- **spec:** keep the gate as fast as before (P50) ([#46](https://github.com/FPGSchiba/theos-editor/pull/46))
- **spec:** judge staged paths in git's spelling (docs) ([#41](https://github.com/FPGSchiba/theos-editor/pull/41))
- **spec:** an exact slope limiter and other changes from the P08 build (docs) ([#40](https://github.com/FPGSchiba/theos-editor/pull/40))
- **spec:** the labels kernel and unknown parameter keys as built (docs) ([#47](https://github.com/FPGSchiba/theos-editor/pull/47))
- **docs:** license the editor under MIT (docs) ([#50](https://github.com/FPGSchiba/theos-editor/pull/50))
- **spec:** git read (P46) ([#52](https://github.com/FPGSchiba/theos-editor/pull/52))
- **spec:** the read tools over MCP (P48) ([#53](https://github.com/FPGSchiba/theos-editor/pull/53))
- **spec:** interiors (P34) ([#55](https://github.com/FPGSchiba/theos-editor/pull/55))
- **spec:** settlements and child maps (P29) ([#54](https://github.com/FPGSchiba/theos-editor/pull/54))
- **spec:** editor shell and Codex (P11) ([#56](https://github.com/FPGSchiba/theos-editor/pull/56))
- **spec:** stop git's process tree with win32job (docs) ([#58](https://github.com/FPGSchiba/theos-editor/pull/58))
- **design:** add the Grid Light theme of Theos UI (docs) ([#63](https://github.com/FPGSchiba/theos-editor/pull/63))
- **spec:** errata of the read tools over MCP (docs) ([#64](https://github.com/FPGSchiba/theos-editor/pull/64))
- **docs:** judge review findings and end the loop as best effort (docs) ([#65](https://github.com/FPGSchiba/theos-editor/pull/65))
- **spec:** git read as built (docs) ([#66](https://github.com/FPGSchiba/theos-editor/pull/66))
- **spec:** git write (P47) ([#70](https://github.com/FPGSchiba/theos-editor/pull/70))
- **spec:** interiors as built (docs) ([#71](https://github.com/FPGSchiba/theos-editor/pull/71))
- **spec:** window chrome (P51) ([#72](https://github.com/FPGSchiba/theos-editor/pull/72))
- **design:** the window chrome of theos ui (P51) ([#73](https://github.com/FPGSchiba/theos-editor/pull/73))
- **spec:** manuscript editor (P12) ([#81](https://github.com/FPGSchiba/theos-editor/pull/81))
- **spec:** start and settings (P14) ([#82](https://github.com/FPGSchiba/theos-editor/pull/82))
- **spec:** agent sessions, review, mcp propose (P07) ([#84](https://github.com/FPGSchiba/theos-editor/pull/84))
- **spec:** releases and the check action (P49) ([#85](https://github.com/FPGSchiba/theos-editor/pull/85))
- **spec:** levels in the generator (P30) ([#80](https://github.com/FPGSchiba/theos-editor/pull/80))
- **spec:** floor frame and places (P31) ([#83](https://github.com/FPGSchiba/theos-editor/pull/83))
- **spec:** settlements and child maps as built (docs) ([#87](https://github.com/FPGSchiba/theos-editor/pull/87))
- **spec:** fast slow tests (P52) ([#94](https://github.com/FPGSchiba/theos-editor/pull/94))
- **spec:** pr watch (P53) ([#96](https://github.com/FPGSchiba/theos-editor/pull/96))
- **spec:** coverage without a cold baseline (P55) ([#100](https://github.com/FPGSchiba/theos-editor/pull/100))
- **spec:** agent sessions, review, mcp propose as built (docs) ([#99](https://github.com/FPGSchiba/theos-editor/pull/99))
- **spec:** manuscript editor as built (docs) ([#98](https://github.com/FPGSchiba/theos-editor/pull/98))
- **spec:** start and settings as built (docs) ([#101](https://github.com/FPGSchiba/theos-editor/pull/101))
- **spec:** pr watch as built (docs) ([#108](https://github.com/FPGSchiba/theos-editor/pull/108))
- **spec:** platforms on every pull request (P54) ([#109](https://github.com/FPGSchiba/theos-editor/pull/109))
- **spec:** floor frame and places as built (docs) ([#104](https://github.com/FPGSchiba/theos-editor/pull/104))
- **spec:** levels in the generator as built (docs) ([#113](https://github.com/FPGSchiba/theos-editor/pull/113))
- **spec:** fifteen-minute gate (P56) ([#114](https://github.com/FPGSchiba/theos-editor/pull/114))
- **spec:** p56 warm times after the build (docs) ([#115](https://github.com/FPGSchiba/theos-editor/pull/115))
- **spec:** releases and the check action as built (docs) ([#123](https://github.com/FPGSchiba/theos-editor/pull/123))
- **spec:** generator layer and generator tools (P09) ([#125](https://github.com/FPGSchiba/theos-editor/pull/125))

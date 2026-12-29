---
status: accepted
date: 2026-12-24
---

# ADR 0017: More languages than two

## Context

The program spoke French and English, with both texts beside the widget. That does not scale to more languages.

## Decision

- French and English stay in the code: they are the languages of the project.
- German, Spanish, Italian, Dutch, Polish and Brazilian Portuguese are in `crates/win/languages`, one file each. A line has the English text, a tab and the translation. The files are compiled into the program.
- The table is in `win` because the file dialogs and the menu of Explorer need it. `ui-kit` passes it on.
- The language is that of Windows, or English. The GitHub tab changes it at once, and `/lang` for one run.
- A test reads the source and fails when a text has no translation, or when a translation loses a value, a link or an access key.

## Consequences

- A changed English text needs its line changed in six files.
- The six translations were made with AI, with the words of `mstsc` as far as known. No native speaker has read them.
- Only languages with Latin letters that read from left to right are there. Others need work on fonts and layout first.

## Since then

2026-12-29: Korean joins them, from a contributor (#75). It is the first language without Latin letters.

- Nothing changed in the fonts: Windows and DirectWrite supply the Korean letters. The seven tabs of the main window were looked at on Windows 11 with `--demo`. The other windows were not, and neither was Linux, where the letters need a Korean font on the computer.
- "Save As..." did not fit in its button. The buttons of that row now grow with their text, and the others give way.
- A changed English text now needs its line changed in seven files.
- Languages read from right to left still need work on the layout first.

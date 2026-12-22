# The Markdown export

What `export` returns and why it looks that way. The principles are in `docs/adr/0009`, decision 7. The host writes the
files; an import (package 2.7b) reads them back.

```
.iris.toml                      marks an Iris export: format version, the two directories, all tags with their colours
Notizen/                        the name comes from the language data
  Einfall.md                    a note at the top level
  Schule/
    .iris.toml                  the folder: id, name, sort, sort_desc, position, created, modified
    Stundenplan.md
Listen/
  Einkauf.md
```

A folder without notes still has its `.iris.toml`, so it is not lost. `Notizen/` and `Listen/` themselves have none: they
are no folders of the workspace, and without content they do not appear.

## Values

The head of a Markdown file is YAML, `.iris.toml` is TOML. Texts are always in double quotes, so that a title such as
`yes` or `12` stays a text, and characters that do not belong into either format are written as `\u0000`. Times are UTC
to the millisecond, like `2027-01-15T08:00:02.234Z`; one outside the years 0 to 9999 is written as epoch milliseconds.

## Notes

The head has `kind: "note"`, `id`, `title` (as written, because the file name is cleaned), `tags`, `pinned`, `position`,
`created` and `modified`. Everything after the line `---` that closes it is the text of the note, byte for byte: also when
it begins with `---` itself, ends its lines with `\r\n` or has no line break at the end.

## Lists

For reading only; an import skips every file with `kind: "list"`. The head has `kind`, `id`, `title`, `color`, `created`
and `modified`. Items stand in the order the list is shown in, sections are headings, subtasks are indented:

```
- [ ] 1,5 kg Mehl (Type 405) #Backen 📍 Wochenmarkt ⏫ 📅 2027-01-16 18:00
  > The description, as a quote.
  - [x] a subtask
```

- In this order: quantity, unit, title, remark, tags, place, priority, due date. What is not set is left out.
- Signs instead of words, so the line needs no language: 🔽 🔼 ⏫ for low, medium and high and 📅 for the due date, as the
  Tasks plugin of Obsidian writes them, and 📍 for the place. A time in another zone than the person's names it.
- A space in a tag becomes `_`, because `#lange Reise` would end after the first word.
- Titles are plain text, so what Markdown would take for markup gets a backslash. A description is Markdown and stays as
  it is, white space at the end of a line included; only its lines all end with `\n`. The quote around it keeps a code
  block that is never closed from swallowing the items after it. How far a tab at the start of a line reaches depends on
  how deep the item is, so code that is indented with a tab may be shown as plain text below a subtask.
- Not in the files: the order of the lists among each other and how a list is sorted, when an item was done, created or
  changed, the address and coordinates of a place, and places that no item points at.

## Names of files and directories

Many targets are stricter than Android's own storage: memory cards with FAT or exFAT, some document providers, and
Windows, where a copy may end up. A name is made from a title in this order:

1. `/ \ : * ? " < > |`, control characters, Unicode's line breaks and characters that reverse text become `_`.
2. Spaces at both ends and dots at the end go; Windows drops them silently.
3. Several dots in a row become one `_`, and so does a dot in front. No path contains `..`, no name is hidden, and
   nothing but the export's own file is called `.iris.toml`.
4. The whole name, with number and extension, has at most 120 bytes of UTF-8. It is cut between two characters, and what
   rule 2 removes is removed again.
5. A name that Windows keeps for a device (`CON`, `PRN`, `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `COM1` to `COM9`, `LPT1` to
   `LPT9`, also with `¹`, `²` or `³`) gets a `_`, whatever its case. A dot does not help there: `NUL.txt` becomes `NUL_.txt`.
6. A title that leaves nothing to see becomes "Unbenannt" (from the language data).

Two names in one directory are the same when they differ only in case, in how an accent is encoded, in invisible
characters or in white space, and "ß" is the same as "ss". That is coarser than any file system we know of: a number too
many does no harm, an overwritten note does.

- Files and directories are compared with each other: a folder "Plan.md" and a note "Plan" both want `Plan.md`.
- Folders come before notes, and among each the oldest first (then by `id`). Whoever comes first keeps the plain name.
- The others get ` (2)`, ` (3)` and so on, in front of the extension. A number that some title has by itself is skipped:
  next to a note "Plan (2)" the second "Plan" becomes `Plan (3).md`.

The limit is for each name. A path through many nested folders can still be longer than a system takes; whoever writes the
files has to expect that one of them fails.

Names follow from the rows alone, so two exports without a change in between are equal. The title in the head, not the
file name, is what counts for an import.

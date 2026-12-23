# Source and provenance

This skill was imported from Vercel's AI SDK repository.

- Upstream project: [vercel/ai](https://github.com/vercel/ai)
- Upstream path: `skills/adr-skill/`
- Imported revision: [`59901f115a829109e09284b126b44ba825ebda9c`](https://github.com/vercel/ai/tree/59901f115a829109e09284b126b44ba825ebda9c/skills/adr-skill)
- Revision date: 2026-12-23

The May 2026 version used previously in another repository was not the import
source for this copy.

## Local adaptations

- The directory is `.agents/skills/adr-skill/`.
- The upstream bootstrap generator and its index template are omitted. This
  repository already has its ADR index.
- ADRs use `docs/decisions/`.
- ADR filenames use `NNNN-YYYY-MM-DD-title.md` instead of a date-only prefix.
- The generator derives its sequence number from existing records and includes
  the identifier in index entries.
- References, examples and helper command paths use this repository's layout.

The latest upstream record format is retained: no YAML frontmatter or explicit
status fields, and no implementation plan or verification checklist in the
ADR. Implementation and verification belong in linked issues and pull
requests.

## Licences and notices

The imported Vercel material is licensed under Apache-2.0. Vercel's root
copyright notice states "Copyright 2023 Vercel, Inc." The licence text is in
[licenses/Apache-2.0.txt](licenses/Apache-2.0.txt).

The ADR template family is based on
[MADR 4.0](https://adr.github.io/madr/). MADR is dual-licensed under MIT and
CC0-1.0. This repository retains the MIT option; its text and copyright notice
are in [licenses/MIT.txt](licenses/MIT.txt).

Local adaptations retain these upstream notices and licences for the imported
material.

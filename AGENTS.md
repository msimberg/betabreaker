# AGENTS.md

## When changing the repository

- Read `docs/architecture.md` and the relevant records in `docs/decisions/`
  before changing architectural boundaries.
- Read and apply `docs/conventions.md` for writing, code comments and
  docstrings, tests, evidence, dependency notices and commit messages.
- Read and apply `.agents/skills/a-philosophy-of-software-design/SKILL.md`
  when designing or reviewing modules, APIs, abstractions or dependencies,
  when reducing complexity, or when information hiding and cognitive load
  matter.
- Keep the change within the requested scope.
- Use `nix develop` for the repository's Nix environment.

## Review

Reviewers of code or API diffs must apply the docstring checklist in
`docs/conventions.md` under `## Code comments`. This covers module docstrings,
caller-focused public-interface contracts, concision, and fidelity to the
implementation.

## Architecture decisions

Use `.agents/skills/adr-skill/SKILL.md` for significant choices with meaningful
alternatives. `docs/decisions/README.md` points to the ADR workflow and holds
the decision index.

`docs/architecture.md` describes the current system. ADRs record why an
architecture changed. Update the architecture document when accepted decisions
or implementation changes alter the current system; do not merely accumulate
proposals in it.

## Reference material

- `docs/research/literature.md`: climbing vision, biomechanics, grading and beta
  planning evidence.
- `docs/research/technology.md`: implementation technologies, licences and
  measured mobile and server capabilities.

Do not repeat research findings or architecture documentation here.

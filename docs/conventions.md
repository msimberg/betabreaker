# Conventions

## Writing

Use ASD-STE100 (Simplified Technical English) for _all_ permanent writing:
commit messages, docstrings, documentation, code comments. Specific technical
terms are allowed when they have specific meaning within the codebase. If there
is an established, common, term for a concept or similar, use that instead of
inventing a new meaning within the codebase. Maintain a glossary of terms in
`../docs/glossary.md` to ensure that the same terms are used for the same
concepts.

Always ensure that the writing works standalone within the repo i.e. that it is
not leaking assumed context from an agent session. The writing has to work even
within a new session or for a human reading the text outside of a session. In
particular, this means never referencing local task identifiers, uncommitted
documents, decisions or discussions that only exist in agent sessions, etc. in
commit messages, documents, code comments etc.

When writing longer-form text like documentation or ADRs, ensure that the
writing progresses logically, starting at a high level moving towards detail. Do
not use terms, phrases, or context unless it's been introduced earlier in the
document, or the terms are conventional across the codebase.

Give each section a clear reader-facing purpose and include material that
serves that purpose. Name the section by what it contains, generically, not with
a question or a summary of the section.

## Code comments

Prefer no inline comments. Simple and well-designed implementations have a smaller
need for explanation. Explain contracts, invariants, constraints and reasons
that the code can't make obvious otherwise. Do not narrate what the next
statements do.

Do not explain why something was changed in code comments (as opposed to what
the current state is). That belongs in commit messages (see Commit messages
section).

Use docstrings at public interfaces where a contract helps the caller. Avoid
documenting the implementation. Prefer documenting the promised contract. Avoid
promising a contract if it's not necessary, i.e. err on the side of
underspecifying the contract.

For changes that add or change modules or public interfaces, reviewers also check:

- Modules have a concise module docstring (`//!` for Rust and a leading
  `/** ... */` block for TypeScript).
- Public interfaces where a contract helps the caller have `///` or JSDoc
  docstrings. These state units, limits, ownership and lifetime, revisions,
  and failure and error contracts with reasons, not implementation steps.
  Trivial self-describing accessors and plain DTO fields do not need restatements.
  Do not promise contracts beyond what the implementation guarantees.
- Reviewers check docstring contracts against the implementation, wire types,
  and constants. A comment alone does not satisfy this check.

## Tests

Tests are also code that needs to be maintained. Prefer adding a few tests that
test the generic behaviour that is required rather than many specific tests for
each tiny detail. Avoid testing implementation details, prefer testing a
contract.

Cover meaningful boundary conditions and observed failures when they affect the
contract, including operational limits and error cases where applicable. Do not
discard necessary coverage merely to keep the test count small.

Run the checks documented in `../README.md` for the changed area and review the
complete diff.

## Evidence and measurements

Distinguish sourced facts, design decisions, inferences and unmeasured
quantities. A plausible explanation is not a measurement. If no measurement is
available, record that instead of inventing a number or a reason for one.

For a technology, runtime or model claim, use a primary source where possible.
State the artefact, version, licence and other context that affects the claim.
Link to the primary source.

## Dependencies and notices

Before adding or changing a dependency, check that its licence permits the
delivered browser distribution. Update `../THIRD_PARTY_NOTICES.md` with the
required notices for delivered code and do not merge unknown or unsuitable
licence obligations.

Update `dependencies.md` only when a component's role, delivered-versus-build
status, licence consequence or non-obvious provenance changes. Leave routine
exact versions and integrity hashes in manifests and lockfiles rather than
copying them into documentation. Keep build-only and development-only packages
distinct from code distributed in `build/web/`.

## Commit messages

Use Conventional Commits for commit messages. Use the body to explain
motivation, alternatives, consequences. If historical context needs to be
explained for the changes, they belong in the commit message, not in code
comments. As for general writing, do not refer to artifacts etc. that only exist
locally or in an agent session. See the writing section for more details.

Do not use commit messages for session progress or status reports.

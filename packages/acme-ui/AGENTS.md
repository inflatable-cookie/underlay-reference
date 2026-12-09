# Agents Guide: acme-ui

## Scope

`acme-ui` is the shared UI package for the Underlay reference workspace.

## Hard Rules

- Use `bun` for JS/TS tasks.
- Keep exports stable and reusable across admin and front apps.
- Prefer shared Underlay-compatible patterns over app-specific wrappers.
- Keep package changes focused on reusable UI or rendering concerns.

## Effigy-First Execution

Root `AGENTS.md` owns the runtime stance; this section only adds what is local
to this scope.

Run `effigy tasks` from `packages/acme-ui/` to see what this package owns, and
prefer `effigy <task>` over raw package commands where Effigy already covers the
path.

## Validation

- `effigy health`
- `effigy validate`

## Reference Docs

Use `../../docs/` as the reference-app docs authority. Do not create package-local planning or report docs.

- `../../docs/knowledge/operations/reference-implementation-notes.md`
- <https://github.com/inflatable-cookie/underlay/blob/09bc8dfa490e7dc38ec9d845e3c4e2e7e2122f6f/docs/guides/090-ui-kit.md>

## Internal Writing Style

Use the repo-local style reference for internal work and normal replies:

- `../../docs/knowledge/contracts/writing-style.md`

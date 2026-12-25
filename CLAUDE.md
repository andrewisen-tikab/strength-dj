## Player code

The Player lives in `player/`. Run commands from there, with Bun 1.5 or later.

- Use Bun's own tools: `bun fmt`, `bun lint`, `bun check`, `bun test`. `bun run verify` runs all four. Settings are in `bunfig.toml`. Don't add Prettier, ESLint, Biome or Vitest.
- Treat all data from outside as `unknown` until a Zod schema has parsed it: files, responses, storage, messages, URLs. Schemas live in `src/schema.ts`, and types are inferred from them.
- No `any`, no unsafe type assertions, no non-null `!`. The linter enforces this. `src/components/ui/` is copied from solid-ui and exempt.
- Prefer TanStack libraries where they fit. The app is on Solid 2, so check that a Solid adapter's peer dependency allows it, and otherwise use the framework-free core package.
- Data from TanStack Query is a deep reactive proxy. Pass it through `snapshot()` before using it in the frame loop, audio or canvas code.

## Mac app code

The Preparation App lives in `prep/`, in Rust and GPUI. Run `cargo fmt`, `cargo clippy --all-targets` and `cargo test` from there.

- The lead-in is written in both apps. Change `shared/lead-in.json` with it, since both test suites read it.
- Search is written in both apps too, and `shared/search.json` is its shared test in the same way.
- When trying the app from a script, set `STRENGTH_DJ_HOME` to a scratch folder so the user's collection is left alone, and `STRENGTH_DJ_SILENT=1` for no sound.

## Testing

Read `docs/agents/testing.md` before checking a change. It says which checks go with which change, how to drive both apps from a script, and what
only the user can judge. CI runs the basics, not the end-to-end tests (`bun run e2e`, and `cargo test --features driver --test app --test random`).

The repo is meant to be public: never commit songs, real covers, `.env` or the address of the live site.

## Agent skills

### Issue tracker

Issues and specs live as GitHub issues in `andrewisen-tikab/strength-dj`, managed with the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

The five default labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.

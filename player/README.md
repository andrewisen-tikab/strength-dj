# Player

The web app that plays prepared tracks during training. Needs Bun 1.5 or later.

```bash
bun install
bun run dev
```

| Command                       | What it does                                    |
| ----------------------------- | ----------------------------------------------- |
| `bun run verify`              | Format check, lint, type check and tests        |
| `bun fmt`                     | Format every file                               |
| `bun lint --fix`              | Fix lint problems                               |
| `bun run build`               | Type check and build the static site to `dist/` |
| `bun scripts/demo-library.ts` | Rewrite the invented tracks in `public/`        |

`public/library.json` lists the tracks. Its format is defined in `src/schema.ts`.

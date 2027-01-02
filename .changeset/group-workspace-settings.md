---
"pnpm": minor
---

You can now group workspace settings under `workspace`. The flat setting names still work.

- `localResolution` decides when a plain version range resolves to a workspace package. It accepts `explicit`, `implicit`, and `prefer`.
- `cycles` accepts `warn`, `ignore`, and `error`.
- `addToRoot` decides what `pnpm add` does in the workspace root without `-w`. It accepts `error`, `warn`, and `allow`.
- `copyLocalDeps` decides whether workspace dependencies are copied or symlinked. It accepts `never`, `when-peers-differ`, and `always`. When it is set, pnpm ignores `injected` in `dependenciesMeta`.
- `syncCopiedDepsAfterScripts` lists the scripts after which pnpm updates the copies.

# BaoGTK

Simple GTK4 / libadwaita OpenBao (Vault-compatible KV) client.

## Version control

**jj is used for version control instead of git.** Prefer `jj` for status, diffs, commits, bookmarks, and push/fetch. Do not use a pager (`jj --no-pager` or `PAGER=cat`) — pagers break agent tooling.

Common mappings:

| Intent | Use |
|--------|-----|
| Status | `jj status` |
| Diff | `jj diff` |
| Log | `jj log --no-pager` |
| Commit | `jj commit -m "..."` (or describe working copy) |
| New change | `jj new` |
| Undo / edit | `jj undo`, `jj edit`, `jj abandon` |
| Bookmarks | `jj bookmark set main -r @` (or project branch name) |
| Push | `jj git push` |
| Fetch | `jj git fetch` |

This repo is colocated with git (`.jj` + `.git`); remotes still go through the git remote via `jj git …`.

## Dev

```bash
nix develop
cargo run
# or
nix run
```

App id / desktop icon: `org.openbao.baogtk`.

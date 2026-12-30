# Update from the template

`.template.json` names the template and holds the version this project has and the answers it was made with. A branch `template` keeps what the template alone makes of these answers. That way Git can tell your changes from the template's.

1. Once: start the branch at the commit that added `.template.json`. That commit must not contain changes of your own.

   ```sh
   git branch template $(git log -1 --diff-filter=A --format=%h -- .template.json)
   ```

   Then push it. In another clone, start from the pushed one: `git branch -f template origin/template`.

2. Commit your work. Then make the new version in a folder beside the project, with the template's address from `.template.json`. `main` can also be a release, like `v6.2.0`.

   ```sh
   git fetch <address> main
   git worktree add --detach ../template-update FETCH_HEAD
   cd ../template-update
   node scripts/init.mjs --from ../y3p/.template.json
   git symbolic-ref HEAD refs/heads/template
   git add -A
   git commit --no-verify -m "chore: update the template"
   ```

3. Merge it:

   ```sh
   cd ../y3p
   git worktree remove --force ../template-update
   git merge template
   pnpm install
   pnpm run check
   ```

Expect conflicts where you and the template changed the same lines, and in parts that you removed:

- Files you deleted: delete them again with `git rm`, then run `node scripts/workspace-yaml.mjs`.
- `pnpm-lock.yaml`: keep yours with `git checkout --ours pnpm-lock.yaml`. `pnpm install` updates it.

To leave files or folders out of updates, because you deleted them or they are now all yours, add them to `.template.json` before step 2:

```json
{
  "skip": [
    "packages/sample-npm",
    "Cargo.toml"
  ]
}
```

Push `main` and `template`. Never squash the merge: the next update would repeat its conflicts.

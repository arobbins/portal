#!/usr/bin/env bash
set -uo pipefail

cd "$(git -C "${1:-.}" rev-parse --show-toplevel)" || exit 1
git_dir=$(git rev-parse --absolute-git-dir)
common_dir=$(git rev-parse --path-format=absolute --git-common-dir)
[[ "$git_dir" != "$common_dir" ]] || exit 0
main_checkout=$(dirname "$common_dir")

ready=target/.worktree-ready
problems=()
while IFS= read -r entry || [[ -n "$entry" ]]; do
  entry=${entry%/}
  [[ -n "$entry" && "$entry" != \#* ]] || continue
  [[ ! -e "$entry" && ! -L "$entry" && -e "$main_checkout/$entry" ]] || continue
  mkdir -p "$(dirname "$entry")"
  cp -cpR "$main_checkout/$entry" "$entry" 2>/dev/null || { rm -rf "$entry"; cp -pR "$main_checkout/$entry" "$entry"; } \
    || problems+=("couldn't copy $entry from the main checkout")
done < <(cat .worktreeinclude 2>/dev/null)
if [[ ! -e "$ready" ]]; then
  scripts/worktree-target.sh >/dev/null 2>&1 || problems+=("the build cache didn't clone, so the first build starts cold")
  npm rebuild --prefix e2e >/dev/null 2>&1 || problems+=("npm rebuild --prefix e2e failed")
fi
url=$(scripts/worktree-database.sh 2>/dev/null) || problems+=("scripts/worktree-database.sh failed (is Postgres running?)")
database=${url##*/}
port=$(cd e2e && node --experimental-strip-types --no-warnings -e 'import("./support/environment.ts").then(m => process.stdout.write(String(m.e2ePort())))' 2>/dev/null)
[[ ${#problems[@]} -gt 0 ]] || { mkdir -p target && touch "$ready"; }

echo "This session works in worktree $(basename "$PWD") (branch $(git branch --show-current)):"
echo "- Edit files under $PWD; Claude never changes the main checkout."
echo "- Its own build cache and compile database ${database%%\?*} (check.sh, the Rust hook and scripts/sqlx-prepare.sh use it), and its own e2e server on :${port:-?} with its own test database (the verify skill's tests)."
echo "- :3000 serves the main checkout, not this worktree: never run topcoat dev or migrate the dev database from here."
echo "- Land finished work on main with the commit skill (scripts/land.py)."
for problem in ${problems[@]+"${problems[@]}"}; do echo "- Setup problem: $problem"; done
exit 0

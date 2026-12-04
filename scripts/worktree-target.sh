#!/usr/bin/env bash
set -euo pipefail

TARGETS=(debug e2e llvm-cov-target walks)

clone() {
  cp -cpR "$1" "$2" 2>/dev/null && return 0
  rm -rf "$2"
  return 1
}

main() {
  cd "$(git rev-parse --show-toplevel)"
  local git_dir common_dir main_checkout dir
  git_dir=$(git rev-parse --absolute-git-dir)
  common_dir=$(git rev-parse --path-format=absolute --git-common-dir)
  [[ "$git_dir" == "$common_dir" ]] && exit 0
  main_checkout=$(dirname "$common_dir")
  mkdir -p target
  for dir in "${TARGETS[@]}"; do
    [[ -d "$main_checkout/target/$dir" && ! -e "target/$dir" ]] || continue
    clone "$main_checkout/target/$dir" "target/$dir" || clone "$main_checkout/target/$dir" "target/$dir" \
      || echo "Couldn't clone target/$dir (needs APFS and a quiet build); it builds from scratch" >&2
  done
  echo "Cloned the main checkout's build cache into $(pwd)/target"
}

main "$@"

#!/bin/sh
set -eu

repo_url="https://github.com/rokbattles/legal.git"
legal_commit="8372f05c80ccd458db3c8efa05e8e6a060be2048"
script_dir="$(cd "$(dirname "$0")" && pwd)"
site_dir="$(cd "${script_dir}/.." && pwd)"
destination="${site_dir}/src/content/legal"

if [ "$#" -gt 1 ] || { [ "$#" -eq 1 ] && [ "$1" != "--check" ]; }; then
  echo "Usage: pnpm -F @rokbattles/site sync:legal [--check]" >&2
  exit 1
fi

# Reuse a complete detached checkout without fetching or changing local files.
# Include ignored files because the full synchronization runs git clean -fdx.
if [ -d "${destination}/.git" ] &&
  current_commit="$(git -C "${destination}" rev-parse --verify HEAD 2>/dev/null)" &&
  [ "${current_commit}" = "${legal_commit}" ] &&
  [ "$(git -C "${destination}" rev-parse --abbrev-ref HEAD)" = HEAD ] &&
  changes="$(git --no-optional-locks -C "${destination}" status --porcelain --ignored --untracked-files=all)" &&
  [ -z "${changes}" ]; then
  echo "Legal docs already at ${legal_commit}."
  exit 0
fi

if [ "${1:-}" = "--check" ]; then
  echo "Expected a clean detached legal checkout at ${legal_commit} in ${destination}." >&2
  echo "Save any local edits before running sync:legal, which discards local changes." >&2
  exit 1
fi

if [ ! -e "${destination}" ]; then
  mkdir -p "${destination}"
  git -C "${destination}" init
  git -C "${destination}" remote add origin "${repo_url}"
fi

if [ ! -d "${destination}/.git" ]; then
  echo "${destination} already exists, but it is not a git repository." >&2
  exit 1
fi

git -C "${destination}" remote set-url origin "${repo_url}"
git -C "${destination}" fetch --depth=1 origin "${legal_commit}"
git -C "${destination}" checkout --detach --force "${legal_commit}"
git -C "${destination}" reset --hard "${legal_commit}"
git -C "${destination}" clean -fdx

current_commit="$(git -C "${destination}" rev-parse HEAD)"
if [ "${current_commit}" != "${legal_commit}" ]; then
  echo "Expected legal docs at ${legal_commit}, got ${current_commit}." >&2
  exit 1
fi

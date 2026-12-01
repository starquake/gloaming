#!/bin/sh
# deploy-pages.sh - put public/ (made by publish.sh) on the gh-pages branch
# of the origin remote, which GitHub Pages serves as the Flatpak repository.
#
#   flatpak/publish.sh https://starquake.github.io/gloaming
#   flatpak/deploy-pages.sh
#
# The branch holds one commit with the current site, replaced each time, so
# old builds do not pile up in git history.
set -eu
cd "$(dirname "$0")/.."
test -f public/gloaming.flatpakrepo || { echo "run flatpak/publish.sh first" >&2; exit 1; }
REMOTE=$(git remote get-url origin)
SITE=$(mktemp -d)
trap 'rm -rf "$SITE"' EXIT
cp -a public/. "$SITE/"
git -C "$SITE" init -q -b gh-pages
git -C "$SITE" add -A
git -C "$SITE" -c user.name="$(git config user.name)" -c user.email="$(git config user.email)" \
    commit -q -m "Flatpak repository, $(date -u +%Y-%m-%d)"
git -C "$SITE" push -q --force "$REMOTE" gh-pages
echo "Pushed public/ to gh-pages of $REMOTE"

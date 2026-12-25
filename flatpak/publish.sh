#!/bin/sh
# publish.sh - build Gloaming and publish it into a signed Flatpak repository.
#
#   flatpak/publish.sh https://example.org/gloaming
#
# The argument is the address public/ will be served from. Everything in
# public/ is static files: copy it to any web host (GitHub Pages, a server,
# a bucket). Running it again adds the new build as an update.
#
# public/
#   repo/                                  the OSTree repository
#   gloaming.flatpakrepo                   adds the repository: flatpak remote-add
#   io.github.starquake.Gloaming.flatpakref  installs the app in one go
#   gloaming.gpg                           the public signing key
#   index.html                             how to install
#
# Only the last three builds are kept. flatpak/deploy-pages.sh puts public/
# on GitHub Pages.
#
# The signing key lives outside the project, in
# ~/.local/share/gloaming-flatpak-repo/gnupg (or $GLOAMING_GPG_HOME).
# Needs: org.flatpak.Builder, org.gnome.Sdk//51 and the rust-stable extension.
set -eu

APP_ID=io.github.starquake.Gloaming
BRANCH=stable
URL=${1:?usage: $0 BASE-URL (where public/ will be served from)}
URL=${URL%/}
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)

GPG_HOME=${GLOAMING_GPG_HOME:-$HOME/.local/share/gloaming-flatpak-repo/gnupg}
KEY=$(gpg --homedir "$GPG_HOME" --list-secret-keys --with-colons | awk -F: '/^fpr/ { print $10; exit }')
if [ -z "$KEY" ]; then
    echo "No signing key in $GPG_HOME" >&2
    exit 1
fi

# Reminders about the key, until they are dealt with
KEY_DIR=$(dirname "$GPG_HOME")
clear_keys=$(gpg --homedir "$GPG_HOME" --with-keygrip --list-secret-keys --with-colons \
    | awk -F: '/^grp/ { print $10 }' \
    | while read -r grip; do gpg-connect-agent --homedir "$GPG_HOME" "KEYINFO $grip" /bye; done \
    | awk '$1 == "S" && $8 == "C"' | wc -l)
if [ "$clear_keys" -gt 0 ]; then
    echo "Reminder: the signing key has no passphrase. Add one with:" >&2
    echo "  gpg --homedir $GPG_HOME --passwd $KEY" >&2
fi
if [ ! -e "$KEY_DIR/backed-up" ]; then
    echo "Reminder: back up $KEY_DIR (the key and its revocation certificate);" >&2
    echo "  without it, users cannot receive updates. Then: touch $KEY_DIR/backed-up" >&2
fi

mkdir -p public
flatpak run org.flatpak.Builder --user --force-clean \
    --default-branch="$BRANCH" \
    --gpg-sign="$KEY" --gpg-homedir="$GPG_HOME" \
    --repo=public/repo \
    build-dir "flatpak/$APP_ID.yml"

flatpak build-update-repo --title=Gloaming --default-branch="$BRANCH" \
    --generate-static-deltas --prune --prune-depth=3 \
    --gpg-sign="$KEY" --gpg-homedir="$GPG_HOME" \
    public/repo

gpg --homedir "$GPG_HOME" --export "$KEY" > public/gloaming.gpg
touch public/.nojekyll   # GitHub Pages: serve the files as they are
GPG_KEY=$(base64 -w0 public/gloaming.gpg)

cat > public/gloaming.flatpakrepo <<EOF
[Flatpak Repo]
Title=Gloaming
Comment=Wallpapers made for your screens
Url=$URL/repo/
DefaultBranch=$BRANCH
GPGKey=$GPG_KEY
EOF

cat > public/$APP_ID.flatpakref <<EOF
[Flatpak Ref]
Name=$APP_ID
Branch=$BRANCH
Title=Gloaming
Url=$URL/repo/
SuggestRemoteName=gloaming
RuntimeRepo=https://dl.flathub.org/repo/flathub.flatpakrepo
IsRuntime=false
GPGKey=$GPG_KEY
EOF

cat > public/index.html <<EOF
<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Gloaming</title>
<style>
  body { font: 16px/1.5 system-ui, sans-serif; max-width: 40rem; margin: 3rem auto; padding: 0 1rem; }
  pre { background: #eee; padding: .75rem; overflow-x: auto; }
  @media (prefers-color-scheme: dark) { body { background: #1e1e1e; color: #ddd; } pre { background: #2a2a2a; } }
</style>
<h1>Gloaming</h1>
<p>Wallpapers for GNOME, made from a seed number and rendered at the exact size
of your screens: synthwave landscapes, planets seen from orbit, suns and
cratered moons, psychedelic swirls, floating neon shapes, glowing lines
following invisible currents, contour maps of invented mountains, neon
cities seen from above, surfaces in relief of metal, paper and stone, and
tangles of thick tubes, and scenes in three dimensions: dunes, stone towers in
mist, crystals, jellyfish, lanterns, brass planetariums, koi ponds,
thunderstorms, meadows, canyons, circuit boards, cats, lasers, black holes,
arcades, old computers and more.</p>
<p>Pick one from the gallery and Gloaming keeps it right in the background:
it renders anew when screens are connected or removed, can follow the time of
day, and can rotate your picks daily.</p>
<p>Version $VERSION. Source and issues:
<a href="https://github.com/starquake/gloaming">github.com/starquake/gloaming</a>.</p>
<h2>Install</h2>
<p>Open <a href="$APP_ID.flatpakref">$APP_ID.flatpakref</a> with GNOME Software, or run:</p>
<pre>flatpak install --user $URL/$APP_ID.flatpakref</pre>
<p>Updates then arrive like those of any other Flatpak. To add only the repository:</p>
<pre>flatpak remote-add --user --if-not-exists gloaming $URL/gloaming.flatpakrepo</pre>
<p>The runtime (GNOME 51) comes from Flathub. Signing key fingerprint:
<code>$KEY</code></p>
</html>
EOF

echo "Published $APP_ID//$BRANCH into public/ for $URL"
echo "Signed with $KEY"

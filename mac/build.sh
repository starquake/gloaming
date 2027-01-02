#!/bin/sh
# Builds Gloaming for macOS: the Rust library, the SwiftUI application on
# top of it, and `mac/build/Gloaming.app`.
#
#   mac/build.sh               for this Mac (cairo from Homebrew stays there)
#   mac/build.sh --standalone  cairo and what it needs are copied into the
#                              application, so it runs on a Mac without them
#
# Needs Rust, Xcode (or its command line tools) and cairo (`brew install
# cairo`).
set -eu

standalone=no
[ "${1:-}" = "--standalone" ] && standalone=yes

cd "$(dirname "$0")/.."
root=$(pwd)

# Where cairo is. Without pkg-config, cargo is told directly.
if command -v brew >/dev/null 2>&1; then
    cairo_lib="$(brew --prefix cairo)/lib"
else
    cairo_lib=/opt/homebrew/lib
fi
if ! command -v pkg-config >/dev/null 2>&1; then
    export SYSTEM_DEPS_CAIRO_NO_PKG_CONFIG=1
    export SYSTEM_DEPS_CAIRO_LIB=cairo
    export SYSTEM_DEPS_CAIRO_SEARCH_NATIVE="$cairo_lib"
fi

cargo build --release -p gloaming-mac -p gloaming-cli

# The gallery's pictures of the built-in wallpapers, so the application
# does not render them at every start. The folder is kept between builds:
# the program leaves it alone when it made those pictures itself.
thumbnails="$root/mac/build/thumbnails"
target/release/gloaming thumbnails "$thumbnails"

export GLOAMING_RUST_LIB_DIR="$root/target/release"
export GLOAMING_CAIRO_LIB_DIR="$cairo_lib"
GLOAMING_SDK_VERSION="$(xcrun --sdk macosx --show-sdk-version)"
export GLOAMING_SDK_VERSION
(cd mac && swift build -c release)
binary="$(cd mac && swift build -c release --show-bin-path)/Gloaming"

app="$root/mac/build/Gloaming.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/Gloaming"
cp -R "$thumbnails" "$app/Contents/Resources/thumbnails"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
sed "s/@VERSION@/$version/g" mac/Info.plist >"$app/Contents/Info.plist"

iconset="$root/mac/build/Gloaming.iconset"
rm -rf "$iconset"
swift mac/icon.swift app/data/icons/scalable/apps/io.github.starquake.Gloaming.svg "$iconset"
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Gloaming.icns"
rm -rf "$iconset"

if [ "$standalone" = yes ]; then
    # Copy every library that is not part of macOS next to the program,
    # and point the program and the libraries at the copies.
    frameworks="$app/Contents/Frameworks"
    mkdir -p "$frameworks"
    # What a file loads that is not part of macOS, as full paths. A library
    # may name another one relative to itself: that one is looked for next
    # to where the library came from ($2).
    foreign() {
        otool -L "$1" | awk 'NR > 1 { print $1 }' | while read -r library; do
            case "$library" in
            /usr/lib/* | /System/*) ;;
            @rpath/* | @loader_path/*)
                beside="${2:-}/$(basename "$library")"
                [ -n "${2:-}" ] && [ -e "$beside" ] && echo "$library=$beside"
                ;;
            @*) ;;
            *) echo "$library=$library" ;;
            esac
        done
    }
    origins="$root/mac/build/origins"
    : >"$origins"
    todo="$app/Contents/MacOS/Gloaming"
    while [ -n "$todo" ]; do
        next=""
        for file in $todo; do
            origin=$(sed -n "s|^$(basename "$file")=||p" "$origins")
            for entry in $(foreign "$file" "$origin"); do
                named=${entry%%=*}
                library=${entry#*=}
                name=$(basename "$library")
                [ "$frameworks/$name" = "$file" ] && continue
                if [ ! -e "$frameworks/$name" ]; then
                    cp -L "$library" "$frameworks/$name"
                    chmod u+w "$frameworks/$name"
                    install_name_tool -id "@rpath/$name" "$frameworks/$name" 2>/dev/null
                    echo "$name=$(cd "$(dirname "$library")" && pwd -P)" >>"$origins"
                    next="$next $frameworks/$name"
                fi
                [ "$named" = "@rpath/$name" ] || install_name_tool -change "$named" "@rpath/$name" "$file" 2>/dev/null
            done
        done
        todo="$next"
    done
    rm -f "$origins"
    install_name_tool -add_rpath "@executable_path/../Frameworks" "$app/Contents/MacOS/Gloaming"
    for library in "$frameworks"/*.dylib; do
        install_name_tool -add_rpath "@loader_path" "$library" 2>/dev/null || true
        codesign --force --sign - "$library"
    done
fi

# Signed for this Mac only; a release needs a Developer ID and a notary.
codesign --force --sign - "$app"

echo "Built $app"

#!/usr/bin/env bash
# make-favorites - (re)build the favourite GNOME dynamic wallpapers.
#
# Each favourite becomes a 24-hour day cycle that follows the real clock,
# listed in Settings > Appearance as "Synthwave <Theme> <seed> (day cycle)".
#
# The sun follows DAYLIGHT below: the shortest day of the year in the
# Netherlands (21 December, De Bilt): sunrise 08:45, sunset 16:29, with a low
# sun at noon. Change it (e.g. 05:20-22:00 for midsummer) and re-run; frames
# made with other sun times are rendered again automatically.
#
# Favourites (theme, seed and optionally a palette):
#   ridges 2         the original abstract neon ridges
#   city 7           square neon skyline over rippling water
#   drive 7          the same skyline over rolling dunes with a winding road
#   drive 7 ember    the same in ember (orange) and in ice (blue)
#   drive 7 ice
#   drive 13 miami   another skyline and road, in miami colours
#   road 13          a road through the hills, no city
#   road 21 vapor    another one, in vapor colours
#
# Frames are hourly, plus every DENSE minutes around sunrise and sunset so
# the sun moves in small steps there (53 frames, ~130 MB as JPEG per
# wallpaper, so about 1 GB for all eight). They go to ~/Pictures/Wallpapers/Generated/dynamic/<name>/.
# Frames that already exist are reused, so a re-run only rewrites the
# slideshow XML; pass --force to render everything again.
#
# Usage:
#   ./make-favorites.sh                 # build all of them
#   ./make-favorites.sh --force         # re-render all frames (~20 minutes)
#   ./make-favorites.sh --activate      # also set "City 7 (day cycle)" as the wallpaper
#   ./make-favorites.sh --jobs 3        # render more frames in parallel (more RAM)

set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

FAVOURITES=(
    "ridges 2"
    "city 7"
    "drive 7"
    "drive 7 ember"
    "drive 7 ice"
    "drive 13 miami"
    "road 13"
    "road 21 vapor"
)
DAYLIGHT="08:45-16:29"   # sunrise-sunset to follow
FADE=1                   # minutes of cross-fade into the next frame (longer = ghost suns)
DENSE=10                 # extra frame every N minutes around sunrise and sunset (0 = hourly only)
FORMAT=jpg               # jpg (~2.5 MB per frame) or png (~16 MB)
CAR=yes                  # yes = add a car on the road (drive and road; ridges and city have no road)
FX="all"                 # extras, e.g. "wet,haze,sky,palms" or "all" (see synthfx.py); empty = none
FX_FOR="drive city road"       # which favourites get the extras: themes, space-separated, or "all"
ACTIVE="city 7"   # the one --activate sets

activate=false
pass=()
while (($#)); do
    case $1 in
        --activate) activate=true ;;
        -h|--help) sed -n '2,33p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) pass+=("$1") ;;
    esac
    shift
done

for fav in "${FAVOURITES[@]}"; do
    read -r theme seed palette <<<"$fav"
    extra=()
    [[ $activate == true && $fav == "$ACTIVE" ]] && extra=(--activate)
    [[ $CAR == yes ]] && extra+=(--car)
    fx=""
    [[ $FX_FOR == all || " $FX_FOR " == *" $theme "* ]] && fx=$FX
    echo "=== $fav"
    ./gnome-dynamic.py --theme "$theme" --seed "$seed" --palette "${palette:-synthwave}" --daylight "$DAYLIGHT" --fade "$FADE" \
        --dense "$DENSE" --format "$FORMAT" --fx "$fx" \
        "${pass[@]}" "${extra[@]}"
done

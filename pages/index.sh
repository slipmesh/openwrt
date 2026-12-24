#!/usr/bin/env bash
# index.sh <site>: prints index.html with the releases and targets <site> holds, newest release first.
set -euo pipefail

rows=$(
  cd "$1" || exit
  find . -name packages.adb -printf '%P\n' | sort -t/ -k1,1Vr -k2 | while IFS=/ read -r release target subtarget _; do
    printf '<tr><td>%s</td><td><code>%s/%s</code></td><td>' "$release" "$target" "$subtarget"
    for apk in "$release/$target/$subtarget"/*.apk; do
      name=${apk##*/}
      printf '<a href="%s">%s</a><br>' "$apk" "${name%.apk}"
    done
    printf '</td></tr>\n'
  done
)
[ -n "$rows" ] || { echo "no packages.adb under $1: run make repo first" >&2; exit 1; }
sed -e '/<!-- targets -->/{r /dev/stdin' -e 'd}' "${BASH_SOURCE%/*}/index.html" <<<"$rows"

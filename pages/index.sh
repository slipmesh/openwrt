#!/usr/bin/env bash
# index.sh: prints index.html with the packages stdin lists, one <release>/<target>/<subtarget>/<file>
# a line, newest release first.
set -euo pipefail

rows=$(sort -t/ -k1,1Vr -k2 | awk -F/ -v releases=https://github.com/slipmesh/openwrt/releases/download '
  NF != 4 || !/\.apk$/ { next }
  $1 FS $2 FS $3 != tag {
    if (tag) print "</td></tr>"
    tag = $1 FS $2 FS $3
    printf "<tr><td>%s</td><td><code>%s/%s</code></td><td>", $1, $2, $3
  }
  { printf "<a href=\"%s/%s\">%s</a><br>", releases, $0, substr($4, 1, length($4) - 4) }
  END { if (tag) print "</td></tr>" }')
[ -n "$rows" ] || { echo "no packages on stdin: run make repo first" >&2; exit 1; }
sed -e '/<!-- targets -->/{r /dev/stdin' -e 'd}' "${BASH_SOURCE%/*}/index.html" <<<"$rows"

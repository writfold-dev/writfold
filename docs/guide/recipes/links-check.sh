#!/bin/sh
# A candidate gate that checks the Markdown links of a draft (#395): every
# `[text](target)` outside a fenced code block gets an answer of its own,
# and a link nobody checked never passes.
#
#   links-check.sh CANDIDATE
#
#   exit 0  every link was checked and is good
#   exit 1  a link is dead; each is named on stdout as `LINE: dead link TARGET (why)`
#   exit 3  no link is dead, but some were not checked; the count is printed
#           (list 3 in unknown_exit, so the gate reads `unknown`)
#
# A dead link wins over an unchecked one. What each link means:
#
#   relative path   (docs/a.md, /docs/a.md)  the file exists in the repository.
#                   "The repository" is LINKS_ROOT when set, else the top of the
#                   git work tree of the current directory (a gate runs under
#                   the KB root). Every relative path is read from that root,
#                   not from the candidate's own directory: the candidate is a
#                   payload kept elsewhere, so its own directory means nothing.
#   path#anchor     as above, and a heading of that file has the anchor as its
#                   slug. A bare #anchor is looked up in the candidate itself.
#                   The slug rule is the forge's (GitHub's), not Writfold's:
#                   lowercase, drop every character except letters, digits,
#                   spaces, `-` and `_`, then spaces become `-`. Two headings
#                   with the same text (GitHub numbers the second `-1`) and
#                   non-ASCII letters are not handled: such an anchor reads
#                   dead here, so check it by hand or leave it to a checker.
#   path#L10-L20    as above, and the file in the work tree has those lines
#   (or #L10)       (a line range in a relative link is read at the work tree).
#   pinned link     LINKS_REPO_URL/blob/<40-hex commit>/path[#L10-L20], where
#                   LINKS_REPO_URL (for example https://github.com/OWNER/REPO)
#                   names this repository: the path exists at that commit, and
#                   the range lies within its lines. A commit this clone does
#                   not have is not checked (unknown), not dead.
#   other absolute  (http:, https:, mailto:, ...) is passed to the program named
#                   in LINKS_CHECKER as `$LINKS_CHECKER URL`: exit 0 is good,
#                   any other status is dead. With no LINKS_CHECKER the link is
#                   not checked. This script opens no connection itself.
#
# It checks that a target exists, not that it is the right one. The gate's
# digest covers this script, so editing it makes earlier receipts stale.
# Needs git and awk.
set -u
CAND=${1:?usage: links-check.sh CANDIDATE}
[ -r "$CAND" ] || { echo "0: cannot read $CAND"; exit 1; }
ROOT=${LINKS_ROOT:-$(git rev-parse --show-toplevel 2>/dev/null)} || ROOT=
[ -n "$ROOT" ] && [ -d "$ROOT" ] || { echo "0: no repository root (set LINKS_ROOT)"; exit 1; }
TMP=$(mktemp -d) || exit 1
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
DEAD=$TMP/dead UNK=$TMP/unknown
: > "$DEAD"; : > "$UNK"
TAB=$(printf '\t')

# LINE<TAB>TARGET for each link; titles and <> around a target are dropped.
awk '
  /^[ \t]*(```|~~~)/ { fence = !fence; next }
  fence { next }
  {
    rest = $0
    while (match(rest, /\]\([^)]*\)/)) {
      t = substr(rest, RSTART + 2, RLENGTH - 3)
      rest = substr(rest, RSTART + RLENGTH)
      sub(/^[ \t]+/, "", t); sub(/[ \t].*$/, "", t)
      gsub(/^<|>$/, "", t)
      if (t != "") print NR "\t" t
    }
  }' "$CAND" > "$TMP/links"

lines_of() { awk 'END { print NR }'; }
slug() { printf '%s' "$1" | LC_ALL=C tr 'A-Z' 'a-z' | LC_ALL=C sed 's/[^a-z0-9 _-]//g; s/ /-/g'; }
has_anchor() { # FILE ANCHOR
  sed -n 's/^ \{0,3\}#\{1,6\}[ \t]\{1,\}//p' "$1" | sed 's/[ \t#]*$//' > "$TMP/headings"
  while IFS= read -r h; do
    [ "$(slug "$h")" = "$2" ] && return 0
  done < "$TMP/headings"
  return 1
}
range_ok() { # FRAGMENT TOTAL: L10 or L10-L20 within 1..TOTAL
  echo "$1" | grep -Eq '^L[0-9]+(-L[0-9]+)?$' || return 1
  a=${1#L}; a=${a%%-*}; b=${1##*L}
  [ "$a" -ge 1 ] && [ "$a" -le "$b" ] && [ "$b" -le "$2" ]
}
dead() { printf '%s: dead link %s (%s)\n' "$1" "$2" "$3" >> "$DEAD"; }
unchecked() { printf '%s: not checked: %s\n' "$1" "$2" >> "$UNK"; }

check_pinned() { # LINE TARGET
  rest=${2#"$LINKS_REPO_URL"/blob/}; frag=
  case $rest in *'#'*) frag=${rest#*#}; rest=${rest%%#*};; esac
  sha=${rest%%/*}; path=${rest#*/}
  echo "$sha" | grep -Eq '^[0-9a-f]{40}$' && [ "$path" != "$rest" ] || { unchecked "$1" "$2"; return; }
  git -C "$ROOT" cat-file -e "$sha^{commit}" 2>/dev/null || { unchecked "$1" "$2"; return; }
  git -C "$ROOT" cat-file -e "$sha:$path" 2>/dev/null || { dead "$1" "$2" "no $path at $sha"; return; }
  [ -n "$frag" ] || return 0
  case $frag in L[0-9]*)
    n=$(git -C "$ROOT" show "$sha:$path" | lines_of)
    range_ok "$frag" "$n" || dead "$1" "$2" "$path has $n lines at $sha";;
  esac
}

check_relative() { # LINE TARGET
  path=${2%%#*}; frag=; case $2 in *'#'*) frag=${2#*#};; esac
  if [ -z "$path" ]; then file=$CAND; path=the candidate
  else file=$ROOT/${path#/}
    [ -f "$file" ] || { dead "$1" "$2" "no file $path"; return; }
  fi
  [ -n "$frag" ] || return 0
  case $frag in
    L[0-9]*) n=$(lines_of < "$file")
      range_ok "$frag" "$n" || dead "$1" "$2" "$path has $n lines";;
    *) has_anchor "$file" "$frag" || dead "$1" "$2" "no heading of $path has the slug $frag";;
  esac
}

while IFS=$TAB read -r line target; do
  case $target in
    "${LINKS_REPO_URL:-//none}"/blob/*) check_pinned "$line" "$target";;
    [A-Za-z]*:*|//*)
      if [ -n "${LINKS_CHECKER:-}" ]; then
        "$LINKS_CHECKER" "$target" >/dev/null 2>&1 || dead "$line" "$target" "$LINKS_CHECKER said dead"
      else unchecked "$line" "$target"; fi;;
    *) check_relative "$line" "$target";;
  esac
done < "$TMP/links"

if [ -s "$DEAD" ]; then cat "$DEAD"; exit 1; fi
if [ -s "$UNK" ]; then
  cat "$UNK"
  echo "0: $(lines_of < "$UNK") link(s) not checked"
  exit 3
fi
exit 0

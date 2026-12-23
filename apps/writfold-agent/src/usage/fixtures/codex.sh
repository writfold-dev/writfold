#!/bin/sh
# A stand-in for `codex app-server` (#1114). It answers from the files beside
# the link it is run by: `1`, `2` and `3` are its replies to the three
# requests, and `hang` makes it a wrapper that starts a child and waits. It
# records what it was given.
d=$(dirname "$0")
{
    for a in "$@"; do echo "arg $a"; done
    echo "cwd $(pwd -P)"
    env
} >"$d/record"
echo $$ >"$d/pid"
if [ -e "$d/hang" ]; then
    sleep 60 &
    echo $! >"$d/child"
    wait
fi
while IFS= read -r line; do
    printf '%s\n' "$line" >>"$d/record"
    case $line in
    *'"method":"initialize"'*) reply=1 ;;
    *'"method":"account/read"'*) reply=2 ;;
    *'"method":"account/rateLimits/read"'*) reply=3 ;;
    *) continue ;;
    esac
    [ -e "$d/$reply" ] && cat "$d/$reply"
done

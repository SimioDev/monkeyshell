#!/bin/sh
id="$1"
case "$id" in
  ''|*[!a-z0-9-]*) echo "invalid prompt id" >&2; exit 2 ;;
esac
dir="$(cd "$(dirname "$0")" && pwd)"
lang=en
for value in "$LC_ALL" "$LC_MESSAGES" "$LANG"; do
  if [ -n "$value" ]; then
    case "$value" in es*) lang=es ;; esac
    break
  fi
done
file="$dir/prompts/$lang/$id.txt"
[ -f "$file" ] || file="$dir/prompts/en/$id.txt"
[ -f "$file" ] || { echo "unknown prompt: $id" >&2; exit 2; }
cat "$file"

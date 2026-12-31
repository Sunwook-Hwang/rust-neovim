#!/bin/sh
# Run beside the downloaded tarball, outside the installed package directory.
set -eu
if [ "$#" -gt 1 ]; then
  echo "Usage: sh $0 [rust-neovim-linux-x86_64.tar.gz]" >&2
  exit 1
fi
archive=${1:-rust-neovim-linux-x86_64.tar.gz}
directory=$(CDPATH= cd -- "$(dirname -- "$archive")" && pwd -P)
archive="$directory/$(basename -- "$archive")"
package=rust-neovim-linux-x86_64
target="$directory/$package"
if [ -L "$target" ]; then
  echo "Refusing to replace a package directory that is a symbolic link: $target" >&2
  exit 1
fi
stage=$(mktemp -d "$directory/.rust-neovim-update.XXXXXX")
trap 'rm -rf -- "$stage" 2>/dev/null || true' EXIT
trap 'exit 1' HUP INT TERM
# Validate and extract before terminating processes or deleting the old package.
tar -tzf "$archive" > "$stage/members"
awk -v root="$package" '
  $0 !~ ("^" root "(/|$)") || $0 ~ /(^|\/)\.\.(\/|$)/ { exit 1 }
' "$stage/members" || {
  echo "Archive contains unexpected paths; existing package left intact." >&2
  exit 1
}
tar -xzf "$archive" -C "$stage"
release="$stage/$package"
if [ ! -f "$release/rvim" ] || [ ! -x "$release/rvim" ] ||
   [ ! -f "$release/usr/bin/nvim" ] || [ ! -x "$release/usr/bin/nvim" ] ||
   [ ! -f "$release/usr/share/nvim/runtime/doc/help.txt" ]; then
  echo "Archive lacks the launcher, executable editor, or runtime; existing package left intact." >&2
  exit 1
fi
if [ -d "$target" ]; then
  echo "Replacing $target. Unsaved work and files in the old package will be lost." >&2
  backup="$stage/old"
  mv -- "$target" "$backup" || {
    echo "Replacement stopped: could not move $target aside; existing package left intact." >&2
    exit 1
  }
  if ! mv -- "$release" "$target"; then
    mv -- "$backup" "$target" 2>/dev/null || true
    echo "Replacement stopped: could not install new package; restored existing package." >&2
    exit 1
  fi
  if ! rm -rf -- "$backup" 2>/dev/null; then
    if [ -n "$(find "$backup" -type f -name '.nfs*' -print -quit 2>/dev/null)" ]; then
      if command -v fuser >/dev/null 2>&1; then
        find "$backup" -type f -name '.nfs*' -exec fuser -k {} \; 2>/dev/null || true
      fi
      rm -rf -- "$backup" 2>/dev/null || true
    fi
    if [ -d "$backup" ]; then
      echo "Warning: installed new package at $target, but old files remain in $backup." >&2
    fi
  fi
else
  mv -- "$release" "$target"
fi
printf 'Installed: %s/rvim\n' "$target"

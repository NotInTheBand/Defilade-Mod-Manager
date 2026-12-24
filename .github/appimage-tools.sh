#!/usr/bin/env bash
# The programs that pack the AppImage become part of it or decide what is in it. Tauri downloads
# them without checking, two of them from releases whose files get replaced. So they are fetched
# here first, from fixed releases, and Tauri uses them because they are already in its cache.
#
# appimage-tools.sh fetch             before the build. Prints what to add to the environment
# appimage-tools.sh check <AppImage>  after it. Fails if something else was used
#
# After an update of Tauri, look up the names and versions in linuxdeploy.rs of tauri-bundler.
set -euo pipefail

cache="${XDG_CACHE_HOME:-$HOME/.cache}/tauri"
runtime="$cache/dmm-runtime-x86_64"
github=https://github.com
# SHA-256, place, address
tools="
f30140a43a0a59e46db21bdefdf749b9e9f2c6946e92afabbacf98b8ae73fb4f $cache/AppRun-x86_64 $github/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64
36a2d7e274d12e1050d0e9ecfe11d339ed54720b2bec464c286d53f8b07f5c62 $cache/linuxdeploy-07333c6-x86_64/linuxdeploy-07333c6-x86_64.AppImage $github/tauri-apps/binary-releases/releases/download/linuxdeploy-07333c6/linuxdeploy-x86_64.AppImage
992d502a248e14ab185448ddf6f6e7d25558cb84d4623c354c3af350c25fccb3 $cache/linuxdeploy-plugin-appimage-x86_64/linuxdeploy-plugin-appimage.AppImage $github/linuxdeploy/linuxdeploy-plugin-appimage/releases/download/1-alpha-20250213-1/linuxdeploy-plugin-appimage-x86_64.AppImage
2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d $runtime $github/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
"

case "${1:-}" in
  fetch)
    while read -r sum file from; do
      [ -n "$sum" ] || continue
      mkdir -p "$(dirname "$file")"
      curl -sSfL --retry 3 -o "$file.new" "$from"
      echo "$sum  $file.new" | sha256sum -c - >&2
      chmod +x "$file.new"
      mv "$file.new" "$file"
    done <<< "$tools"
    echo "LDAI_RUNTIME_FILE=$runtime"
    ;;
  check)
    # Tauri would have added what it didn't find under these names.
    while read -r sum file from; do
      [ -n "$sum" ] || continue
      echo "$sum  $file" | sha256sum -c -
    done <<< "$tools"
    wanted=$(printf '%s\n' "$tools" | awk 'NF { print $2 }' | sort)
    # Tauri carries this one in itself, and package-lock.json fixes Tauri.
    there=$(find "$cache" -type f ! -path "$cache/gstreamer-1.0/x86_64/libgsttauriasset.so" | sort)
    if [ "$wanted" != "$there" ]; then
      echo "::error::Tauri packed the AppImage with other tools than the ones checked here:"
      diff <(echo "$wanted") <(echo "$there") || true
      exit 1
    fi
    # The start of an AppImage is the runtime. Only the 16 bytes of a checksum are filled in later.
    size=$(stat -c %s "$runtime")
    # cmp ends with an error when anything differs, which is normal here.
    differs=$( (cmp -l -n "$size" "$runtime" "$2" || true) | wc -l)
    if [ "$differs" -gt 16 ]; then
      echo "::error::$2 doesn't start with the checked runtime ($differs bytes differ)."
      exit 1
    fi
    echo "$2: packed with the checked tools"
    ;;
  *)
    echo "appimage-tools.sh fetch | check <AppImage>" >&2
    exit 2
    ;;
esac

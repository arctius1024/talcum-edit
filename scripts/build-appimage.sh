#!/usr/bin/env bash
# Builds the AppImage, with spellchecking that works on other distributions.
#
# Enchant loads its Hunspell plugin from an absolute path of the machine it was built
# on. linuxdeploy bundles neither the plugin nor a changed path, so elsewhere no
# dictionary would be found. This adds the plugin, and makes the path relative to the
# AppImage's usr folder, where AppRun starts Talcum (as Tauri does for WebKitGTK).
#
# Extra arguments go to `tauri build`.
set -euo pipefail
cd "$(dirname "$0")/.."

lib="$(ldconfig -p | awk '/libenchant-2\.so\.2 .*x86-64/ { print $NF; exit }')"
[ -n "$lib" ] || { echo "libenchant-2 not found" >&2; exit 1; }
# Without its "-2", which some builds append at run time.
plugins="$(grep -aoE '/usr/lib[A-Za-z0-9_/-]*/enchant' "$lib" | grep -v debug | head -n1)"
[ -n "$plugins" ] && [ -f "$plugins-2/enchant_hunspell.so" ] ||
  { echo "Enchant's Hunspell plugin not found" >&2; exit 1; }

work="$PWD/src-tauri/target/appimage"
mkdir -p "$work"
# Same length, so nothing else in the library moves.
sed "s#$plugins#././${plugins#/usr}#g" "$lib" > "$work/libenchant-2.so.2"
chmod 755 "$work/libenchant-2.so.2"
cp "$plugins-2/enchant_hunspell.so" "$work/"
cat > "$work/tauri.conf.json" <<JSON
{
  "bundle": { "linux": { "appimage": { "files": {
    "/usr/lib/libenchant-2.so.2": "target/appimage/libenchant-2.so.2",
    "$plugins-2/enchant_hunspell.so": "target/appimage/enchant_hunspell.so"
  } } } }
}
JSON

npm run tauri build -- --bundles appimage --config "$work/tauri.conf.json" "$@"

appdir=src-tauri/target/release/bundle/appimage/Talcum.AppDir
if ! grep -aq "././${plugins#/usr}" "$appdir/usr/lib/libenchant-2.so.2" ||
  [ ! -f "$appdir$plugins-2/enchant_hunspell.so" ] ||
  ! compgen -G "$appdir/usr/lib/libhunspell*" > /dev/null; then
  echo "The AppImage is missing parts of the spellchecker" >&2
  exit 1
fi

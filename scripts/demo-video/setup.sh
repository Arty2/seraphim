#!/usr/bin/env bash
# Gets everything the demo video needs, on Ubuntu 24.04 as root: Wine and the other
# programs, the released app, the voice. Safe to run again.
#   setup.sh <release tag, as v0.5.8-beta | folder of an unpacked build, with seraphim.exe>
# Everything goes in $DEMO_WORK (default ~/.cache/seraphim-demo-video), outside the repository.
set -euo pipefail

TAG=${1:?a release tag, or the folder of an unpacked build}
[ -d "$TAG" ] && TAG=$(cd "$TAG" && pwd)
export DEMO_WORK=${DEMO_WORK:-$HOME/.cache/seraphim-demo-video}
MODELS=https://github.com/k2-fsa/sherpa-onnx/releases/download
VOICE_SHA=60703707bc05ccd48d60e1eb723f38b07d6e474795a0b6a588d7220400e0f7a4
mkdir -p "$DEMO_WORK"
cd "$DEMO_WORK"

apt-get update -qq
DEBIAN_FRONTEND=noninteractive apt-get install -y -qq wine wine64 xvfb mesa-vulkan-drivers \
  pulseaudio pulseaudio-utils ffmpeg fonts-inter libcairo2 python3-venv unzip curl >/dev/null

[ -x venv/bin/python ] || python3 -m venv venv
venv/bin/pip -q install numpy scipy pillow python-xlib cairosvg soundfile sherpa-onnx

if [ -d "$TAG" ]; then
  [ -f "$TAG/seraphim.exe" ] || { echo "no seraphim.exe in $TAG"; exit 1; }
  rm -rf app
  cp -r "$TAG" app
elif [ "$(cat app/.tag 2>/dev/null)" != "$TAG" ]; then
  zip=seraphim-$TAG-windows-x64.zip
  curl -fsSLO "https://github.com/Arty2/seraphim/releases/download/$TAG/$zip"
  # The SHA-256 GitHub reports for the release's zip.
  sha=$(curl -fsSL "https://api.github.com/repos/Arty2/seraphim/releases/tags/$TAG" |
    venv/bin/python -c 'import json, sys
print(next(a["digest"] for a in json.load(sys.stdin)["assets"] if a["name"] == sys.argv[1]).removeprefix("sha256:"))' "$zip")
  echo "$sha  $zip" | sha256sum -c
  rm -rf app
  unzip -q "$zip" -d app
  echo "$TAG" > app/.tag
  rm "$zip"
fi

if [ ! -f voice-model/model.onnx ]; then
  curl -fsSL -o voice.tar.bz2 "$MODELS/tts-models/kokoro-multi-lang-v1_0.tar.bz2"
  echo "$VOICE_SHA  voice.tar.bz2" | sha256sum -c
  mkdir -p voice-model
  tar xjf voice.tar.bz2 -C voice-model --strip-components=1
  rm voice.tar.bz2
fi
# Only for say.py --check, 600 MB: CHECK=1 setup.sh
if [ -n "${CHECK:-}" ] && [ ! -d whisper ]; then
  curl -fsSL "$MODELS/asr-models/sherpa-onnx-whisper-small.en.tar.bz2" -o whisper.tar.bz2
  mkdir -p whisper
  tar xjf whisper.tar.bz2 -C whisper --strip-components=1
  rm whisper.tar.bz2
fi

# Wine 9 aborts with some inherited variables, so it gets a clean environment.
wine() {
  env -i HOME="$HOME" PATH=/usr/bin:/bin WINEPREFIX="$DEMO_WORK/wine" WINEDEBUG=-all \
    /usr/lib/wine/wine64 "$@" >/dev/null 2>&1
}
wine wineboot -i
# 137.5 %: small enough for the whole layout, large enough to read at 1080p.
wine reg add 'HKCU\Control Panel\Desktop' /v LogPixels /t REG_DWORD /d 132 /f
# The desktop's colour, which compose.py cuts out (drive.KEY).
wine reg add 'HKCU\Control Panel\Colors' /v Background /d '255 0 255' /f
# Inter stands in for Segoe UI, which isn't free.
fonts=$DEMO_WORK/wine/drive_c/windows/Fonts
inter=/usr/share/fonts/opentype/inter
cp $inter/Inter-Regular.otf "$fonts/segoeui.ttf"
cp $inter/Inter-SemiBold.otf "$fonts/seguisb.ttf"
cp $inter/Inter-Bold.otf "$fonts/segoeuib.ttf"
cp $inter/Inter-Light.otf "$fonts/segoeuisl.ttf"
env -i WINEPREFIX="$DEMO_WORK/wine" /usr/lib/wine/wineserver -w
echo "ready in $DEMO_WORK"

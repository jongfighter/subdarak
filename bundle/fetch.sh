#!/usr/bin/env bash
# 설치 파일에 넣을 엔진과 ffmpeg를 준비한다. Windows에서는 Git Bash로 실행한다.
set -euo pipefail
trap 'echo "묶음 준비 실패: $BASH_COMMAND" >&2' ERR
LLAMA_VERSION=b13718
FFMPEG_VERSION=9.1
FFMPEG_ARCHIVE="ffmpeg-$FFMPEG_VERSION.tar.xz"
FFMPEG_URL="https://ffmpeg.org/releases/$FFMPEG_ARCHIVE"
FFMPEG_OPTIONS=(--disable-autodetect --disable-doc --disable-debug
  --disable-ffplay --disable-ffprobe --disable-network
  --disable-encoders --enable-encoder=pcm_s16le
  --disable-muxers --enable-muxer=pcm_s16le --disable-shared --enable-static)
FFMPEG_CONFIGURE="./configure ${FFMPEG_OPTIONS[*]} (macOS: MACOSX_DEPLOYMENT_TARGET=13.3; Windows: MSYS2 UCRT64, --extra-ldflags=-static)"
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT="$ROOT/bundle/out"
WORK="$ROOT/bundle/work"
fetch() { curl -fsSL --output "$2" "$1"; }
case "$(uname -s)" in
  Darwin) PLATFORM=macos-arm64; TARGET=aarch64-apple-darwin; EXT=tar.gz; EXE=; PYTHON=python3 ;;
  Linux) PLATFORM=ubuntu-vulkan-x64; TARGET=x86_64-unknown-linux-gnu; EXT=tar.gz; EXE=; PYTHON=python3 ;;
  MINGW*|MSYS*) PLATFORM=win-vulkan-x64; TARGET=x86_64-pc-windows-msvc; EXT=zip; EXE=.exe; PYTHON=python ;;
  *) echo '지원하지 않는 시스템입니다.' >&2; exit 1 ;;
esac
# 여기에 모은 파일 하나가 고지문의 한 항목이 되고, 파일 이름이 제목이 된다.
NOTICES="$WORK/notices"
mkdir -p "$WORK"
rm -rf "$OUT" "$NOTICES" "$WORK/llama"
mkdir -p "$OUT/engine/licenses" "$NOTICES" "$WORK/llama"
# Git Bash에는 unzip이 없다. Windows의 tar가 zip을 푼다.
unzip_to() { /c/Windows/System32/tar.exe -xf "$(cygpath -w "$1")" -C "$(cygpath -w "$2")"; }
ARCHIVE="llama-$LLAMA_VERSION-bin-$PLATFORM.$EXT"
fetch "https://github.com/ggml-org/llama.cpp/releases/download/$LLAMA_VERSION/$ARCHIVE" "$WORK/$ARCHIVE"
if [[ "$EXT" == zip ]]; then
  unzip_to "$WORK/$ARCHIVE" "$WORK/llama"
else
  tar -xzf "$WORK/$ARCHIVE" -C "$WORK/llama"
fi
# 실행 파일은 둘만, 동적으로 불러 쓰는 라이브러리는 모두 둔다.
while IFS= read -r -d '' file; do
  name=$(basename "$file")
  case "$name" in
    llama|llama.exe|llama-server|llama-server.exe|*.dll|*.so.1|*.1.dylib)
      cp -L "$file" "$OUT/engine/$name" ;;
    *.so|*-impl.dylib)
      if [[ ! -L "$file" ]]; then cp "$file" "$OUT/engine/$name"; fi ;;
  esac
done < <(find "$WORK/llama" \( -type f -o -type l \) -print0)

if [[ "$PLATFORM" == win-* ]]; then
  # 재배포할 수 있는 것은 Visual Studio의 Redist 폴더에 있는 파일이다.
  REDIST=$(ls -d "/c/Program Files/Microsoft Visual Studio"/*/*/VC/Redist/MSVC/14.*/x64/Microsoft.VC*.CRT | sort -V | tail -1)
  for dll in msvcp140.dll vcruntime140.dll vcruntime140_1.dll; do
    cp "$REDIST/$dll" "$OUT/engine/$dll"
  done
fi
"$OUT/engine/llama$EXE" licenses > "$NOTICES/llama.cpp"

# Linux 설치 파일은 시스템의 ffmpeg를 쓴다.
if [[ "$PLATFORM" != ubuntu-* ]]; then
  BUILT="$WORK/ffmpeg-built-$FFMPEG_VERSION"
  if [[ ! -f "$BUILT/ffmpeg$EXE" ]]; then
    fetch "$FFMPEG_URL" "$WORK/$FFMPEG_ARCHIVE"
    if [[ "$PLATFORM" == win-* ]]; then
      MSYSTEM=UCRT64 CHERE_INVOKING=1 /c/msys64/usr/bin/bash.exe -l "$(cygpath -m "$ROOT/bundle/ffmpeg.sh")" \
        "$(cygpath -m "$WORK/$FFMPEG_ARCHIVE")" "$(cygpath -m "$BUILT")" "${FFMPEG_OPTIONS[@]}" --extra-ldflags=-static
    else
      MACOSX_DEPLOYMENT_TARGET=13.3 bash "$ROOT/bundle/ffmpeg.sh" "$WORK/$FFMPEG_ARCHIVE" "$BUILT" "${FFMPEG_OPTIONS[@]}"
    fi
  fi
  cp "$BUILT/ffmpeg$EXE" "$OUT/engine/ffmpeg$EXE"
  cp "$BUILT/notices/"* "$NOTICES/"
  {
    echo "Source code: $FFMPEG_ARCHIVE, published beside the installers; also $FFMPEG_URL"
    echo "Configured with: $FFMPEG_CONFIGURE"
    echo
    cat "$BUILT/notices/FFmpeg"
  } > "$NOTICES/FFmpeg"
fi
cp "$ROOT/crates/boxes/silero/LICENSE" "$NOTICES/Silero VAD"
if [[ "$PLATFORM" == win-* ]]; then
  echo "msvcp140.dll, vcruntime140.dll and vcruntime140_1.dll are Distributable Code of Microsoft Visual Studio, Copyright Microsoft Corporation. They are licensed under Microsoft's terms, not under those of this program: use them only with it, do not modify them and do not distribute them separately." > "$NOTICES/Microsoft Visual C++ runtime"
fi
"$PYTHON" -X utf8 "$ROOT/bundle/notices.py" "$TARGET" "$OUT/engine/licenses/THIRD-PARTY.txt" "$NOTICES/"*
echo "묶음 준비: $OUT/engine"

#!/usr/bin/env bash
# 설치 파일에 넣을 엔진과 ffmpeg를 준비한다. Windows에서는 Git Bash로 실행한다.
set -euo pipefail
trap 'echo "묶음 준비 실패: $BASH_COMMAND" >&2' ERR
LLAMA_VERSION=b13718
FFMPEG_VERSION=9.1
# 더 오래된 npm은 llama.cpp 웹 화면의 잠금 파일을 받아들이지 않는다.
NPM_VERSION=11.21.3
# llama.cpp 웹 화면에 쓰인 remark-math, rehype-katex는 꾸러미에 라이선스 글이 없다.
REMARK_MATH_COMMIT=76c14978ff6805011b8c56727c54104a511b9055
GST_PLUGIN_TAURI_VERSION=0.0.2
# 그 플러그인에만 들어가는 크레이트
GST_CRATES=(gstreamer-0.25.4 gstreamer-base-0.25.4 muldiv-1.0.1 kstring-2.0.5 atomic_refcell-0.1.14
  option-operations-0.6.1 num-traits-0.2.19 num-integer-0.1.47 num-rational-0.4.2)
PLAMO_REVISION=ac627e5679d01c716bddea731fa310a1b57f1d43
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

# 웹 화면은 llama 라이브러리 안에 들어 있어, 같은 판의 소스에서 꾸러미를 받아 글을 모은다.
WEB="$WORK/llama-web"
rm -rf "$WEB"
mkdir -p "$WEB"
fetch "https://github.com/ggml-org/llama.cpp/archive/refs/tags/$LLAMA_VERSION.tar.gz" "$WORK/llama-source.tar.gz"
tar -xzf "$WORK/llama-source.tar.gz" -C "$WEB" --strip-components=1 "llama.cpp-$LLAMA_VERSION/ui"
(cd "$WEB/ui/apps/chat" && npx --yes "npm@$NPM_VERSION" ci --ignore-scripts --no-audit --no-fund)
mkdir -p "$WEB/ui/remarkjs/remark-math"
fetch "https://raw.githubusercontent.com/remarkjs/remark-math/$REMARK_MATH_COMMIT/license" "$WEB/ui/remarkjs/remark-math/license"
"$PYTHON" -B -X utf8 "$ROOT/bundle/ui_notices.py" "$WEB/ui" "$NOTICES/llama.cpp web interface"

# Tauri가 Linux 설치 파일에 넣는 GStreamer 플러그인(libgsttauriasset.so)
if [[ "$PLATFORM" == ubuntu-* ]]; then
  GST="$WORK/gstreamer"
  rm -rf "$GST"
  mkdir -p "$GST"
  fetch "https://raw.githubusercontent.com/tauri-apps/tauri-gstreamer-plugin/gst-plugin-tauri-v$GST_PLUGIN_TAURI_VERSION/LICENSE-MIT" "$GST/LICENSE-MIT"
  {
    echo "libgsttauriasset.so: gst-plugin-tauri $GST_PLUGIN_TAURI_VERSION, https://github.com/tauri-apps/tauri-gstreamer-plugin"
    echo
    cat "$GST/LICENSE-MIT"
    for name in "${GST_CRATES[@]}"; do
      fetch "https://static.crates.io/crates/${name%-*}/$name.crate" "$GST/$name.crate"
      tar -xzf "$GST/$name.crate" -C "$GST"
      printf '\n%s\n\n' "$name, https://crates.io/crates/${name%-*}"
      find "$GST/$name" -maxdepth 1 -type f \( -name 'COPYRIGHT*' -o -name 'LICENSE*' \) -exec cat {} +
    done
  } > "$NOTICES/GStreamer plugin"
fi

# 번역 모델 PLaMo의 약관 전문
for language in en ja; do
  fetch "https://huggingface.co/pfnet/plamo-3-translate-8b-GGUF/resolve/$PLAMO_REVISION/LICENSE/$language" "$OUT/engine/licenses/PLaMo-LICENSE.$language.txt"
done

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
    # 원본은 지금만 있다. MSYS2에는 Python이 없어 ffmpeg.sh가 아니라 여기서 모은다.
    "$PYTHON" -B -X utf8 "$ROOT/bundle/ffmpeg_notices.py" "$WORK/ffmpeg-src" "$BUILT/notices/FFmpeg files under other terms"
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
"$PYTHON" -B -X utf8 "$ROOT/bundle/notices.py" "$TARGET" "$OUT/engine/licenses/THIRD-PARTY.txt" "$NOTICES/"*
echo "묶음 준비: $OUT/engine"

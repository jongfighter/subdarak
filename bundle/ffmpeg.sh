#!/usr/bin/env bash
# ffmpeg를 원본에서 빌드한다: ffmpeg.sh <원본> <결과 폴더> <configure 옵션>...
# fetch.sh가 부른다. Windows에서는 MSYS2(UCRT64)에서 돈다.
set -euo pipefail
trap 'echo "ffmpeg 빌드 실패: $BASH_COMMAND" >&2' ERR
archive=$1
out=$2
shift 2
exe=
if [[ -n "${MSYSTEM:-}" ]]; then
  archive=$(cygpath -u "$archive")
  out=$(cygpath -u "$out")
  exe=.exe
  pacman -Sy --noconfirm --needed make diffutils mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-nasm
fi
src="$(dirname "$out")/ffmpeg-src"
rm -rf "$src" "$out"
mkdir -p "$src" "$out/notices"
tar -xf "$archive" -C "$src" --strip-components=1
cd "$src"
./configure "$@"
make -j 4
cat LICENSE.md COPYING.LGPLv2.1 > "$out/notices/FFmpeg"
if [[ -n "$exe" ]]; then
  # 정적으로 함께 링크되는 것
  cp /ucrt64/share/licenses/crt/COPYING.MinGW-w64-runtime.txt "$out/notices/mingw-w64 runtime"
  cp /ucrt64/share/licenses/libwinpthread/COPYING "$out/notices/winpthreads"
fi
cp "ffmpeg$exe" "$out/ffmpeg$exe"

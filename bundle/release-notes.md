The first public version: subtitles for your own films, transcribed and translated by AI on your own PC. The [README](https://github.com/jongfighter/subdarak/blob/main/README.en.md) shows how to start.

## Install
**Windows** `.exe`, **Linux** `.deb`, **macOS** (Apple Silicon) `.dmg`. You need a graphics card with 8 GB of its own memory, or a Mac with 16 GB. The programs are not signed:
- Windows: if a warning appears, press "More info", then "Run anyway".
- macOS: move the app to Applications, then run `xattr -dr com.apple.quarantine /Applications/subdarak.app`

The Windows and macOS installers contain ffmpeg 9.1 (LGPL 2.1). Its source is `ffmpeg-9.1.tar.xz` below; how it was built is in `bundle/ffmpeg.sh` and `bundle/fetch.sh`.

---

처음 공개하는 판입니다. 내 영상의 말을 내 PC의 AI로 받아 적고 번역해 자막을 만듭니다. 시작하는 방법은 [README](https://github.com/jongfighter/subdarak)에 있습니다.

## 설치
메모리 8GB 이상의 외장 그래픽카드(맥은 메모리 16GB 이상)가 필요합니다. 서명하지 않은 프로그램입니다.
- Windows: 실행 경고가 나오면 **추가 정보**, **실행**을 누릅니다.
- macOS: 앱을 응용 프로그램으로 옮긴 뒤 `xattr -dr com.apple.quarantine /Applications/subdarak.app`

Windows와 macOS 설치 파일에는 ffmpeg 9.1(LGPL 2.1)이 들어 있습니다. 원본은 아래 `ffmpeg-9.1.tar.xz`, 빌드한 방법은 `bundle/ffmpeg.sh`와 `bundle/fetch.sh`에 있습니다.

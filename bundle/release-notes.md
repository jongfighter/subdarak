## What's new
- **Updating is one click.** When a new version is out, a line appears at the top of the window: press **업데이트** (update). subdarak downloads it, installs it, opens again and goes on with its work. In a terminal: `subdarak-cli update`.
- **Windows:** running a newer installer now replaces the old version without questions. Settings, list and AI stay.
- **PCs with different versions keep working together.** Until now one unknown message cut the connection without a word. Now the rest goes on, and the window says what to update.
- If an older subdarak still runs in the background after an update, the new one takes over its work.

**From 0.1.0:** install this version yourself once. On Linux and macOS quit subdarak first (tray icon, **종료**).

## Install
**Windows** `.exe`, **Linux** `.deb`, **macOS** (Apple Silicon) `.dmg`. You need a graphics card with 8 GB of its own memory, or a Mac with 16 GB. The programs are not signed:
- Windows: if a warning appears, press "More info", then "Run anyway".
- macOS: move the app to Applications, then run `xattr -dr com.apple.quarantine /Applications/subdarak.app`

The Windows and macOS installers contain ffmpeg 9.1 (LGPL 2.1). Its source is `ffmpeg-9.1.tar.xz` below; how it was built is in `bundle/ffmpeg.sh` and `bundle/fetch.sh`.

---

## 바뀐 점
- **업데이트를 단추 하나로 합니다.** 새 판이 나오면 창 위쪽에 한 줄이 나옵니다. **업데이트**를 누르면 받아서 깔고, 다시 열려 하던 일을 이어서 합니다. 터미널에서는 `subdarak-cli update`입니다.
- **Windows:** 새 설치 파일을 열면 묻지 않고 옛 판을 바꿉니다. 설정, 목록, AI는 남습니다.
- **판이 다른 PC끼리도 함께 씁니다.** 지금까지는 모르는 내용이 하나만 와도 말없이 연결이 끊겼습니다. 이제 나머지는 그대로 하고, 무엇을 업데이트할지 창에 나옵니다.
- 업데이트한 뒤에도 뒤에서 옛 subdarak이 돌고 있으면 새 것이 일을 넘겨받습니다.

**0.1.0을 쓰고 있었다면:** 이번 한 번은 직접 받아 깝니다. Linux와 macOS에서는 먼저 subdarak을 끕니다(트레이 아이콘의 **종료**).

## 설치
메모리 8GB 이상의 외장 그래픽카드(맥은 메모리 16GB 이상)가 필요합니다. 서명하지 않은 프로그램입니다.
- Windows: 실행 경고가 나오면 **추가 정보**, **실행**을 누릅니다.
- macOS: 앱을 응용 프로그램으로 옮긴 뒤 `xattr -dr com.apple.quarantine /Applications/subdarak.app`

Windows와 macOS 설치 파일에는 ffmpeg 9.1(LGPL 2.1)이 들어 있습니다. 원본은 아래 `ffmpeg-9.1.tar.xz`, 빌드한 방법은 `bundle/ffmpeg.sh`와 `bundle/fetch.sh`에 있습니다.

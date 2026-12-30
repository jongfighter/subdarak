# subdarak (서브다락)

[English](README.en.md) | [사용 설명서](docs/manual.ko.md)

subdarak은 영상 자막을 만드는 데스크톱 프로그램입니다. 영상 폴더를 고르면 일본어, 영어, 중국어 등 30가지 언어의 대사를 글로 받아 적고(전사), 한국어나 영어로 번역합니다.

완성한 자막은 영상과 같은 폴더에 저장하며, 번역본은 `영상.srt`, 원어본은 `영상.ja.srt` 이름으로 만듭니다. 음성 인식과 번역을 모두 내 컴퓨터 그래픽카드로 처리하므로 영상과 대사를 외부 서버로 보내지 않습니다. 다만 다른 컴퓨터와 일을 나누도록 켜면 고른 컴퓨터로 소리 조각과 대사를 보내며, 기본은 꺼져 있습니다. AI 모델을 몰라도 기본 설정 그대로 바로 쓰면 됩니다.

![영상 네 편을 고른 폴더 화면](docs/folder.png)

## 실행 환경

자막을 만들려면 아래 사양 이상의 컴퓨터와 모델 저장 공간 7.8GB가 필요합니다. 사양이 이보다 낮거나 PC 내장 그래픽만 있으면 자막을 만들 수 없습니다.

| 운영체제 | 최소 사양 |
|---|---|
| Windows 64비트 | 외장 그래픽카드 (전용 메모리 8GB 이상) |
| Debian 계열 Linux (Ubuntu 24.04 이상 등) | 외장 그래픽카드 (전용 메모리 8GB 이상) |
| macOS 13.3 이상 | Apple Silicon, 메모리 16GB 이상 |

인터넷은 설치, 업데이트, 모델 내려받기에 필요합니다. subdarak은 창을 열 때와 그 뒤 하루에 한 번 GitHub에 새 버전이 있는지 묻습니다. 사용자 정보는 보내지 않고, 인터넷이 없으면 그냥 넘어갑니다. 자막 작업은 전부 내 컴퓨터에서 처리합니다.

## 설치

[Releases](../../releases)에서 운영체제에 맞는 설치 파일을 받습니다. 설치 파일에 코드 서명이 없어 Windows와 macOS에서 처음 실행할 때 경고 창이 나옵니다.

### Windows

`.exe` 파일을 실행합니다. 경고 창이 나오면 추가 정보, 실행을 차례로 누릅니다.

### Linux

`.deb` 파일을 받은 뒤 터미널에서 설치합니다.

```sh
sudo apt install ./subdarak_*.deb
```

### macOS

`.dmg` 파일을 열어 앱을 응용 프로그램 폴더로 옮긴 뒤 터미널에서 아래 명령을 실행합니다.

```sh
xattr -dr com.apple.quarantine /Applications/subdarak.app
```

### 업데이트

새 버전이 나오면 창 위쪽에 알림 줄이 나옵니다. 거기서 **업데이트** 단추를 누르면 subdarak이 새 버전을 내려받아 설치하고 창을 다시 엽니다. 하던 작업은 이어지고, 설정과 모델은 남습니다.

터미널에서는 `subdarak-cli update`를 실행합니다.

## 첫 자막 만들기

1. subdarak을 열고 **폴더 고르기**를 누릅니다. 영상이 있는 폴더로 들어가 **이 폴더 더하기**를 누릅니다.
2. 자막을 만들 영상에 표시합니다. 아무것도 표시하지 않으면 subdarak이 폴더 전체를 처리합니다.
3. **자막 만들기**를 누릅니다.
4. 처음 한 번은 기본 모델 7.8GB를 받아야 합니다. 안내 창에서 **받고 시작**을 누르면 subdarak이 모델을 내려받은 뒤 작업을 바로 시작합니다.

세부 설정과 문제 해결 방법은 [사용 설명서](docs/manual.ko.md)에 있습니다.

## 주요 기능

- 폴더 전체나 선택한 영상의 자막을 한 번에 만듭니다. 번역 없이 원어 자막만 만들어도 됩니다.
- 작업 도중에 일시정지하거나 순서를 바꿉니다. 컴퓨터를 껐다 켜도 subdarak이 중단한 곳부터 이어서 처리합니다.
- 소리가 깨진 영상이라도 subdarak이 읽을 수 있는 구간에는 자막을 만들고, 빠진 구간이 1분을 넘으면 빠진 분량을 알려 줍니다.
- Hugging Face의 다른 번역 모델은 이름만 입력해 추가합니다. 다만 GGUF 형식만 추가할 수 있습니다.
- 집 안 다른 컴퓨터를 원격으로 다루거나, 두 컴퓨터에 영상을 나눠 작업을 맡깁니다. 버전이 다른 컴퓨터끼리도 보통은 원격 제어와 작업 나누기를 할 수 있습니다. 버전이 호환되지 않으면 어느 컴퓨터를 업데이트해야 하는지 창에서 알려 줍니다.

## 주의할 점

- 프로그램 화면과 터미널 문구는 아직 한국어로만 나옵니다.
- 생성형 AI가 만든 자막이므로 틀린 내용이 나올 수 있습니다.
- 볼 권리가 있는 영상에만 써야 합니다. 권리자 허락 없이 자막을 올리거나 나누면 저작권을 침해할 위험이 있습니다.
- subdarak은 다른 컴퓨터와 주고받는 내용을 암호화하지 않습니다. 원격 연결 기능은 처음에 꺼져 있으며, 집 안 네트워크에서만 켜야 합니다.

## 사용하는 모델

전사와 번역 모델은 처음 쓸 때 subdarak이 Hugging Face에서 내려받습니다. 말소리 구간을 찾는 작은 모델(Silero VAD)은 설치 파일에 들어 있습니다. 모델을 따로 고르지 않아도 subdarak이 기본 전사·번역 모델 두 가지를 자동으로 씁니다.

| 단계 | 모델 | 지원 언어 | 라이선스 |
|---|---|---|---|
| 전사 (기본) | [Qwen3-ASR 1.7B](https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF) | 30가지 (자동 감지) | Apache-2.0 |
| 전사 | [Cohere Transcribe 2.0](https://huggingface.co/ggml-org/cohere-transcribe-2.0-GGUF) | 14가지 (직접 선택) | Apache-2.0 |
| 번역 (기본) | [PLaMo 3 Translate](https://huggingface.co/pfnet/plamo-3-translate-8b-GGUF) | 20가지 | PLaMo Community License |
| 번역 | [Index-Translate 9B](https://huggingface.co/IndexTeam/Index-Translate-9B-GGUF) | 30가지 | Apache-2.0 |

나머지 10가지 언어는 설정에서 Index-Translate 9B로 바꿔 번역합니다.

> [!IMPORTANT]
> 기본 번역 모델 PLaMo(Built with PLaMo)는 개인이 취미나 학술로 쓸 때 무료입니다. 업무나 영리 목적으로 쓰려면 개인도 회사도 Preferred Networks에 미리 등록해야 합니다. 소속 조직 안에서 쓰는 것도 업무 목적으로 봅니다. 본인이나 계열사 가운데 직전 회계연도 매출이 10억 엔을 넘는 곳이 있으면 별도 상업 라이선스가 필요합니다. 18세 미만은 사는 나라에서도 아직 미성년자일 때만 법정대리인의 동의가 있어야 합니다. 자세한 조건은 [PLaMo Community License](https://plamo.preferredai.jp/info/plamo-community-license-en)에 있습니다.

## 개발자 안내

### 빌드

[Rust](https://rustup.rs)를 설치한 뒤 저장소 폴더에서 다음 명령을 실행합니다.

```sh
cargo build                 # 전체 빌드
cargo run -p gui            # 창 실행 (cargo build 먼저 실행)
cargo run -p app            # 터미널 화면 실행
```

Windows는 Visual Studio C++ Build Tools(Desktop development with C++), macOS는 `xcode-select --install`이 먼저 필요합니다.

Linux에서는 빌드하기 전에 필수 패키지를 먼저 설치합니다.

```sh
sudo apt install build-essential libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libxdo-dev libssl-dev
```

직접 빌드해 실행할 때 subdarak은 `ffmpeg`와 [llama.cpp](https://github.com/ggml-org/llama.cpp)(b13718 이상)의 `llama-server`, `llama`를 환경 변수 `PATH`에서 찾습니다. `llama`와 `llama-server`는 같은 폴더에 두고 그 폴더를 `PATH`에 넣습니다(`ffmpeg`는 `PATH` 어디에 있어도 됩니다).

### 참여하기

버그 제보와 기능 제안은 [Issues](../../issues)에 한국어나 영어로 남겨 주세요. 코드를 고치기 전에 [CONTRIBUTING.md](CONTRIBUTING.md)와 코드 지침인 [AGENTS.md](AGENTS.md)를 먼저 읽어 주세요.

## 라이선스

이 저장소의 코드는 [MIT-0](LICENSE) 라이선스를 따릅니다. 출처를 밝히지 않고 자유롭게 써도 됩니다. 설치 파일에 함께 들어가는 프로그램과 라이브러리는 각자의 라이선스를 따릅니다.

- [llama.cpp](https://github.com/ggml-org/llama.cpp): MIT
- 음성 구간 감지(Voice Activity Detection, VAD): [Silero VAD](https://github.com/snakers4/silero-vad), MIT
- [ffmpeg](https://ffmpeg.org) 9.1: LGPL 2.1. Windows와 macOS 설치 파일에만 들어갑니다. 릴리스에서 소스 코드를 함께 제공합니다.
- Rust 크레이트: MIT, Apache-2.0 등. 라이선스 전문은 설치 폴더의 `engine/licenses/THIRD-PARTY.txt`에 있습니다.
- `msvcp140.dll`, `vcruntime140.dll`, `vcruntime140_1.dll`: Microsoft 조건을 따릅니다. 이 파일은 수정하거나 따로 배포하면 안 됩니다.

# subdarak (서브다락)

[English](README.en.md) | [사용 설명서](docs/manual.ko.md)

subdarak은 영상 폴더를 고르면 자막을 만들어 주는 데스크톱 프로그램입니다. 일본어, 영어, 중국어 등 30가지 언어의 대사를 받아 적고, 한국어나 영어로 번역합니다. 음성 인식(Automatic Speech Recognition, ASR)과 번역을 모두 내 컴퓨터의 그래픽카드로 처리하므로 영상과 대사를 외부 서버로 보내지 않습니다.

![영상 네 편을 고른 폴더 화면](docs/folder.png)

## 주요 기능

- 폴더 전체나 고른 영상의 자막을 한 번에 만듭니다. 번역 없이 원어 자막만 만들어도 됩니다.
- 자막을 영상과 같은 폴더에 저장합니다. 번역은 `영상.srt`, 원어는 `영상.ja.srt`입니다.
- 작업 도중에 일시정지하거나 순서를 바꿉니다. 컴퓨터를 꺼도 다음에 켜면 이어서 합니다.
- 소리가 깨진 영상도 읽을 수 있는 구간은 자막을 만들고, 1분 넘게 빠지면 얼마나 빠졌는지 알려 줍니다.
- Hugging Face에 있는 다른 번역 모델은 이름만 적으면 추가됩니다.
- 집에 있는 다른 컴퓨터를 원격으로 다루고, 영상을 두 컴퓨터에 나눠 맡깁니다.

## 최소 사양

| 운영체제 | 그래픽카드와 메모리 |
|---|---|
| Windows 64비트 | 전용 메모리 8GB 이상의 외장 그래픽카드 |
| Ubuntu 24.04 이상 등 Debian 계열 Linux | 전용 메모리 8GB 이상의 외장 그래픽카드 |
| macOS 13.3 이상 | Apple Silicon, 메모리 16GB 이상 |

모델을 저장할 디스크 공간도 7.8GB 필요합니다. 사양이 이보다 낮으면 자막을 만들 수 없습니다.

## 설치

[Releases](../../releases)에서 운영체제에 맞는 파일을 받습니다. 코드 서명을 하지 않은 프로그램이라 Windows와 macOS가 처음 실행할 때 경고합니다.

| 운영체제 | 파일 | 설치 방법 |
|---|---|---|
| Windows | `.exe` | 파일을 실행합니다. 경고 창이 나오면 추가 정보, 실행을 차례로 누릅니다. |
| Linux | `.deb` | `sudo apt install ./subdarak_*.deb` |
| macOS | `.dmg` | 앱을 응용 프로그램 폴더로 옮긴 뒤 `xattr -dr com.apple.quarantine /Applications/subdarak.app`을 실행합니다. |

## 첫 자막 만들기

1. subdarak을 열고 **폴더 고르기**를 누릅니다. 영상이 있는 폴더로 들어가 **이 폴더 더하기**를 누릅니다.
2. 자막을 만들 영상에 표시합니다. 표시하지 않으면 폴더 전체를 처리합니다.
3. **자막 만들기**를 누릅니다.
4. 처음 한 번은 모델 7.8GB를 받아야 합니다. **받고 시작**을 누르면 내려받은 뒤 바로 작업을 시작합니다.

자세한 사용법과 문제 해결 방법은 [사용 설명서](docs/manual.ko.md)에 있습니다.

## 사용하는 모델

모델은 설치 파일에 들어 있지 않습니다. subdarak이 처음 쓸 때 Hugging Face에서 내려받습니다.

| 단계 | 모델 | 지원 언어 | 라이선스 |
|---|---|---|---|
| 전사(기본) | [Qwen3-ASR 1.7B](https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF) | 30가지, 자동 감지 | Apache-2.0 |
| 전사 | [Cohere Transcribe 2.0](https://huggingface.co/ggml-org/cohere-transcribe-2.0-GGUF) | 14가지, 직접 선택 | Apache-2.0 |
| 번역(기본) | [PLaMo 3 Translate](https://huggingface.co/pfnet/plamo-3-translate-8b-GGUF) | 20가지 | PLaMo Community License |
| 번역 | [Index-Translate 9B](https://huggingface.co/IndexTeam/Index-Translate-9B-GGUF) | 30가지 | Apache-2.0 |

> [!IMPORTANT]
> 기본 번역 모델은 Preferred Networks의 PLaMo입니다(Built with PLaMo). 개인은 무료로 씁니다. 회사 업무에 쓰려면 Preferred Networks에 등록해야 하고, 연 매출이 10억 엔을 넘는 회사는 따로 계약해야 합니다. 조건은 [PLaMo Community License](https://plamo.preferredai.jp/info/plamo-community-license-en)에 있습니다.

## 알아 둘 점

- 화면은 아직 한국어로만 나옵니다.
- 생성형 AI가 만든 자막이라 틀린 곳이 나오기도 합니다.
- 볼 권리가 있는 영상에만 사용하세요. 권리자의 허락 없이 자막을 올리거나 나누면 저작권을 침해할 위험이 있습니다.
- 다른 컴퓨터와 주고받는 내용은 암호화하지 않습니다. 이 기능은 처음에 꺼져 있으며, 집 안 네트워크에서만 켜세요.

## 빌드

[Rust](https://rustup.rs)를 설치한 뒤 저장소 폴더에서 실행합니다.

```
cargo build                 # 전체 빌드
cargo run -p gui            # 창 (cargo build를 먼저 실행)
cargo run -p app            # 터미널 화면
```

Linux에서는 먼저 필요한 패키지를 설치합니다.

```
sudo apt install build-essential libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libxdo-dev libssl-dev
```

직접 빌드한 프로그램은 `ffmpeg`와 [llama.cpp](https://github.com/ggml-org/llama.cpp)(b13718 이상)의 `llama-server`, `llama`를 환경 변수 `PATH`에서 찾습니다.

## 참여하기

버그와 제안은 [Issues](../../issues)에 한국어나 영어로 남겨 주세요. 코드를 고치기 전에 [CONTRIBUTING.md](CONTRIBUTING.md)와 코드 지침 [AGENTS.md](AGENTS.md)를 읽어 주세요.

## 라이선스

이 저장소의 코드는 [MIT-0](LICENSE)입니다. 출처를 밝히지 않고 자유롭게 써도 됩니다. 설치 파일에 함께 들어가는 프로그램은 각자의 라이선스를 따릅니다.

- [llama.cpp](https://github.com/ggml-org/llama.cpp): MIT
- 음성 구간 감지(Voice Activity Detection, VAD) 모델 [Silero VAD](https://github.com/snakers4/silero-vad): MIT
- [ffmpeg](https://ffmpeg.org) 9.1: 약소 일반 공중 사용 허가서(Lesser General Public License, LGPL) 2.1. Windows와 macOS 설치 파일에만 들어가며, 소스 코드를 릴리스에 함께 올립니다.
- Rust 크레이트: MIT, Apache-2.0 등. 라이선스 전문은 설치 폴더의 `engine/licenses/THIRD-PARTY.txt`에 있습니다.
- `msvcp140.dll`, `vcruntime140.dll`, `vcruntime140_1.dll`: Microsoft의 조건을 따릅니다. 이 파일을 수정하거나 따로 배포하면 안 됩니다.

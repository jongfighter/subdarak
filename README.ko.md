# subdarak

[English](README.md) · [사용 설명서](docs/manual.ko.md)

영상 폴더를 고르고 누르면 자막이 생깁니다. 내 PC에서 도는 로컬 AI 모델이 일하며, 모든 일은 내 PC에서 합니다.

- 폴더째 또는 한 편씩 **전사**(영상에서 쓰는 말 그대로의 자막)와 **번역**(한국어, 영어)을 시킵니다. 자막은 영상 옆에 생깁니다. 번역은 `영상.srt`, 영상에서 쓰는 말의 자막은 `영상.ja.srt`입니다.
- 30가지 말을 알아듣고, 영상에서 쓰는 말은 저절로 알아냅니다.
- AI 모델을 몰라도 됩니다. 한 번 묻고, 필요한 것을 받아서 시작합니다.
- 일시정지, 이어서, 먼저, 취소가 됩니다. 도중에 PC를 꺼도 다음에 이어서 합니다.
- 소리가 중간에 깨진 영상도 읽을 수 있는 곳은 모두 읽습니다.
- 창과 터미널 화면이 있습니다. Windows, Linux, macOS에서 돕니다.
- 고급: 다른 PC의 subdarak을 집 안 네트워크에서 다룰 수 있습니다. 처음 한 번만 숫자를 보고 허용합니다.

![영상 네 편을 고른 폴더 화면](docs/folder.png)

## 설치
[Releases](../../releases)에서 받습니다. Windows는 `.exe`, Linux는 `.deb`, macOS(Apple Silicon)는 `.dmg`입니다. **최저 사양: 메모리 8GB 이상의 외장 그래픽카드(맥은 메모리 16GB 이상의 Apple Silicon). 그보다 낮으면 쓸 수 없습니다.** 서명하지 않은 프로그램이라 처음 열 때 경고가 나올 수 있습니다. [설치 방법](docs/manual.ko.md#2-설치-새-판-지우기)을 보세요.

## 네 번 눌러 첫 자막
1. subdarak을 열고 **폴더 고르기**를 눌러, 영상이 있는 폴더에 들어가 **이 폴더 더하기**를 누릅니다.
2. 영상에 표시합니다(아무것도 표시하지 않으면 폴더 전체입니다). 영상에서 쓰는 말은 **자동**, 번역할 말은 **한국어**입니다. 바꿔도 됩니다.
3. **자막 만들기**를 누릅니다.
4. 처음에는 **받고 시작**을 누릅니다. 7.8GB를 한 번만 받습니다.

![AI를 받을지 묻는 창](docs/question.png)

## 빌드
```
cargo build                 # 전부
cargo run -p app            # 터미널 화면
cargo run -p gui            # 창 (cargo build 를 먼저 합니다)
```
Linux는 `build-essential libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libxdo-dev libssl-dev`가 필요합니다. 직접 빌드하면 `ffmpeg`, 그리고 [llama.cpp](https://github.com/ggml-org/llama.cpp)(b13718 이상)의 `llama-server`와 `llama`가 PATH에 있어야 합니다. 코드 지침은 [AGENTS.md](AGENTS.md)에 있습니다.

모델은 설명서 파일(`boxes/*.toml`)로 꽂습니다.

## 문제 알리기와 고치기
문제는 [Issues](../../issues)에 적어 주세요. 직접 고치려면 [CONTRIBUTING.md](CONTRIBUTING.md)를 먼저 보세요. 한국어와 영어 모두 됩니다.

## 알아 둘 것
- 자막은 생성형 AI가 만듭니다. 틀릴 수 있습니다.
- 볼 권리가 있는 영상에만 쓰세요. 만든 자막을 권리자 허락 없이 올리거나 나누면 저작권 침해가 될 수 있습니다.
- 다른 PC와 주고받는 내용은 암호화하지 않습니다. 집 안 네트워크에서만 쓰세요.

## 라이선스
이 저장소의 코드는 [MIT-0](LICENSE)입니다. 마음대로 써도 되고 출처를 적지 않아도 됩니다.

함께 들어가는 것은 각자의 라이선스를 따릅니다.
- [llama.cpp](https://github.com/ggml-org/llama.cpp): MIT.
- [ffmpeg](https://ffmpeg.org): LGPL 2.1. Windows와 macOS 설치 파일에는 9.1 원본을 그대로 빌드해 담고, 원본은 릴리스에 함께 올립니다. Linux 설치 파일은 시스템의 ffmpeg를 씁니다.
- [Silero VAD](https://github.com/snakers4/silero-vad): MIT.
- Rust 크레이트: MIT, Apache-2.0 등. 라이선스 글은 모두 설치 폴더의 `engine/licenses/THIRD-PARTY.txt`에 있습니다.
- Windows 설치 파일의 `msvcp140.dll`, `vcruntime140.dll`, `vcruntime140_1.dll`은 Microsoft의 것이고 Microsoft의 조건을 따릅니다. 고치거나 따로 떼어 나눠 주면 안 됩니다.
- 모델은 프로그램에 들어 있지 않습니다. 처음 쓸 때 Hugging Face에서 받으며, 각 모델의 라이선스를 따릅니다.
  - 전사 [Qwen3-ASR](https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF), [Cohere Transcribe](https://huggingface.co/ggml-org/cohere-transcribe-2.0-GGUF): Apache-2.0.
  - 번역 [PLaMo 3 Translate](https://huggingface.co/pfnet/plamo-3-translate-8b-GGUF) (기본값, **Built with PLaMo**): [PLaMo Community License](https://plamo.preferredai.jp/info/plamo-community-license-en). 개인은 무료입니다. 회사 일에 쓰려면 만든 곳에 등록해야 하고, 한 해 매출이 10억 엔을 넘으면 따로 계약해야 합니다.
  - 번역 [Index-Translate](https://huggingface.co/IndexTeam/Index-Translate-9B-GGUF): Apache-2.0.

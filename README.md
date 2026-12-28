# subdarak

[한국어](README.ko.md) · [Manual](docs/manual.en.md)

Pick a folder of videos, press a button, and subtitles appear. Local AI models do the work, all on your own PC.

- Order a whole folder or single films: **transcription** (subtitles in the spoken language) and **translation** (into Korean or English). The files appear next to the video: the translation as `film.srt`, the spoken language as `film.ja.srt`.
- 30 languages, and the spoken one is found by itself.
- You do not need to know anything about AI models: subdarak asks once, downloads what it needs and starts.
- Pause, resume, move to the front, cancel. If you turn the PC off halfway, the work continues next time.
- Videos with broken sound are read everywhere they can be read.
- A window and a terminal screen. Runs on Windows, Linux and macOS.
- Advanced: control subdarak on another PC in your home network. You allow it once by comparing a number.

The window is in Korean only for now. The [manual](docs/manual.en.md) gives the meaning of every button.

![The folder screen with four films chosen](docs/folder.png)

## Install
Get the installer from [Releases](../../releases): `.exe` for Windows, `.deb` for Linux, `.dmg` for macOS (Apple Silicon). **Minimum: a graphics card with 8 GB of its own memory (on a Mac: Apple Silicon with 16 GB). It does not work with less.** The programs are not signed, so you may see a warning the first time. See [installing](docs/manual.en.md#2-install-update-remove).

## First subtitles in four steps
1. Open subdarak, press **폴더 고르기** (choose a folder), open the folder with your videos and press **이 폴더 더하기** (add this folder).
2. Tick the films (tick nothing for the whole folder). The spoken language is **자동** (automatic) and the target is **한국어** (Korean); change them if you like.
3. Press **자막 만들기** (make subtitles).
4. The first time, press **받고 시작** (download and start). It is 7.8 GB, once.

![The question before the AI is downloaded](docs/question.png)

## Build
```
cargo build                 # everything
cargo run -p app            # terminal screen
cargo run -p gui            # window (run cargo build first)
```
Linux needs `build-essential libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libxdo-dev libssl-dev`. A build of your own needs `ffmpeg`, and `llama-server` and `llama` from [llama.cpp](https://github.com/ggml-org/llama.cpp) (b13718 or newer), on the PATH. Code rules are in [AGENTS.md](AGENTS.md) (Korean).

Models are plugged in with description files (`boxes/*.toml`).

## Problems and changes
Tell us about a problem in [Issues](../../issues). To change something yourself, read [CONTRIBUTING.md](CONTRIBUTING.md) first. English and Korean are both fine.

## Good to know
- The subtitles are made by generative AI and can be wrong.
- Use it only for videos you have the right to watch. Publishing or sharing the subtitles without the rights holder's permission can infringe copyright.
- What is sent between PCs is not encrypted. Use it only in your home network.

## Licence
The code in this repository is [MIT-0](LICENSE). Use it as you like; you do not have to credit it.

The parts that come with it keep their own licences:
- [llama.cpp](https://github.com/ggml-org/llama.cpp): MIT.
- [ffmpeg](https://ffmpeg.org): LGPL 2.1. The Windows and macOS installers contain a build of the unchanged 9.1 source, which is published beside them in every release. The Linux package uses the ffmpeg of your system.
- [Silero VAD](https://github.com/snakers4/silero-vad): MIT.
- Rust crates: MIT, Apache-2.0 and similar licences. All licence texts are in `engine/licenses/THIRD-PARTY.txt` in the installed folder.
- `msvcp140.dll`, `vcruntime140.dll` and `vcruntime140_1.dll` in the Windows installer belong to Microsoft and follow Microsoft's terms: do not modify them or pass them on separately.
- The models are not part of the program. They are downloaded from Hugging Face at first use, and each follows its own licence:
  - Transcription, [Qwen3-ASR](https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF) and [Cohere Transcribe](https://huggingface.co/ggml-org/cohere-transcribe-2.0-GGUF): Apache-2.0.
  - Translation, [PLaMo 3 Translate](https://huggingface.co/pfnet/plamo-3-translate-8b-GGUF) (the default, **Built with PLaMo**): [PLaMo Community License](https://plamo.preferredai.jp/info/plamo-community-license-en). Free for personal use. Business use needs registration with the maker, and above 1 billion yen of yearly sales a contract.
  - Translation, [Index-Translate](https://huggingface.co/IndexTeam/Index-Translate-9B-GGUF): Apache-2.0.

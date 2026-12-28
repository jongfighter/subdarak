# subdarak

[한국어](README.md) | [Manual](docs/manual.en.md)

subdarak is a desktop program that makes subtitles for a folder of videos. It writes down what is said in 30 languages, such as Japanese, English and Chinese, and translates it into Korean or English. Speech recognition and translation both run on your own graphics card, so neither the videos nor what is said in them is sent to a server.

![The folder screen with four films chosen](docs/folder.png)

## What it does

- Makes subtitles for a whole folder or for the films you pick. You can also have only the spoken language written down.
- Saves the files next to the video: the translation as `film.srt`, the spoken language as `film.ja.srt`.
- Lets you pause and reorder the work. If you turn the PC off, it continues next time.
- Reads films with broken sound wherever they can be read, and tells you what is missing if more than a minute is lost.
- Takes other translation models from Hugging Face: type the name and it is added.
- Controls subdarak on another PC at home, or shares the films between two PCs.

## What you need

| System | Graphics card and memory |
|---|---|
| Windows, 64-bit | A graphics card with 8 GB of its own memory |
| Debian-based Linux such as Ubuntu 24.04 or newer | A graphics card with 8 GB of its own memory |
| macOS 13.3 or newer | Apple Silicon with 16 GB of memory |

The models take another 7.8 GB of disk space. With less than this, subtitles cannot be made.

## Install

Get the file for your system from [Releases](../../releases). The programs are not signed, so Windows and macOS warn you the first time.

| System | File | How |
|---|---|---|
| Windows | `.exe` | Run it. If a warning appears, press "More info", then "Run anyway". |
| Linux | `.deb` | `sudo apt install ./subdarak_*.deb` |
| macOS | `.dmg` | Move the app to Applications, then run `xattr -dr com.apple.quarantine /Applications/subdarak.app` |

## First subtitles

The window is in Korean only for now. The [manual](docs/manual.en.md) gives the meaning of every button.

1. Open subdarak and press **폴더 고르기** (choose a folder). Open the folder with your videos and press **이 폴더 더하기** (add this folder).
2. Tick the films. If you tick nothing, the whole folder is done.
3. Press **자막 만들기** (make subtitles).
4. The first time, 7.8 GB of models must be downloaded. Press **받고 시작** (download and start); the work starts when the download is done.

## Models

The models are not part of the installer. subdarak downloads them from Hugging Face when they are first needed.

| Step | Model | Languages | Licence |
|---|---|---|---|
| Transcription (default) | [Qwen3-ASR 1.7B](https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF) | 30, found by itself | Apache-2.0 |
| Transcription | [Cohere Transcribe 2.0](https://huggingface.co/ggml-org/cohere-transcribe-2.0-GGUF) | 14, you choose | Apache-2.0 |
| Translation (default) | [PLaMo 3 Translate](https://huggingface.co/pfnet/plamo-3-translate-8b-GGUF) | 20 | PLaMo Community License |
| Translation | [Index-Translate 9B](https://huggingface.co/IndexTeam/Index-Translate-9B-GGUF) | 30 | Apache-2.0 |

> [!IMPORTANT]
> The default translation model is PLaMo by Preferred Networks (Built with PLaMo). It is free for personal use. Business use needs registration with Preferred Networks, and companies with more than 1 billion yen of yearly sales need a contract. The terms are in the [PLaMo Community License](https://plamo.preferredai.jp/info/plamo-community-license-en).

## Good to know

- The subtitles are made by generative AI and can be wrong.
- Use it only for videos you have the right to watch. Publishing or sharing the subtitles without the rights holder's permission can infringe copyright.
- What is sent between PCs is not encrypted. This function is off at first; turn it on only in your home network.

## Build

Install [Rust](https://rustup.rs), then run this in the repository folder:

```
cargo build                 # everything
cargo run -p gui            # window (run cargo build first)
cargo run -p app            # terminal screen
```

Linux needs some packages first:

```
sudo apt install build-essential libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libxdo-dev libssl-dev
```

A build of your own looks for `ffmpeg`, and for `llama-server` and `llama` from [llama.cpp](https://github.com/ggml-org/llama.cpp) (b13718 or newer), on the `PATH`.

## Taking part

Tell us about bugs and ideas in [Issues](../../issues), in English or Korean. Before changing code, read [CONTRIBUTING.md](CONTRIBUTING.md) and the code rules in [AGENTS.md](AGENTS.md) (Korean).

## Licence

The code in this repository is [MIT-0](LICENSE): use it as you like, without naming the source. What comes with it in the installers keeps its own licence.

- [llama.cpp](https://github.com/ggml-org/llama.cpp) and the voice activity model [Silero VAD](https://github.com/snakers4/silero-vad): MIT
- [ffmpeg](https://ffmpeg.org) 9.1: LGPL 2.1. Only in the Windows and macOS installers; its source is published beside them in every release.
- Rust crates: MIT, Apache-2.0 and similar. All licence texts are in `engine/licenses/THIRD-PARTY.txt` in the installed folder.
- `msvcp140.dll`, `vcruntime140.dll` and `vcruntime140_1.dll`: under Microsoft's terms. Do not modify them or pass them on separately.

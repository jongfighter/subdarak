# Contributing

[한국어](#한국어)

## Telling us about a problem
Open an [issue](../../issues) with what you did, what happened, your system and your graphics card. The window shows the reason in one line; copy it, but take out your user name, folder paths and film names first. Please do not write what is said in your films either.

## Changing something
1. For anything bigger than a small fix, open an issue first, so that no work is wasted.
2. Install [Rust](https://rustup.rs) and what the [README](README.en.md#build) lists. `cargo build` builds everything, `cargo test` runs the tests (on Linux and macOS they need Python 3).
3. The window can be looked at without any AI or films (needs Node.js): `node crates/gui/dev/preview.mjs`, then open the address it prints. Words after `#` change what is shown, for example `http://127.0.0.1:7148/#first,missing`; they are listed at the top of `crates/gui/dev/bridge.js`.
4. [AGENTS.md](AGENTS.md) (Korean) has the code rules. In short: keep it simple, one file does one thing and stays under 500 lines, no code for problems that have not happened, one or two tests for each behaviour a user would miss.
5. A new model usually needs only a description file. To try one, put it into the `boxes` folder of the app folder (manual, section 17). To ship it with subdarak, add it to `boxes/` and to `BUILT_IN` in `crates/boxes/src/manual.rs`.
6. If a screen or behaviour changes, change both manuals in `docs/`.

## Making a release
1. Raise `version` in `Cargo.toml` (the only place) and run `cargo check`, which writes it into `Cargo.lock`. Never publish the same number twice: installed copies compare it.
2. Write what changed at the top of `bundle/release-notes.md`, in English and Korean.
3. Push, wait for the build, then push the tag (`v0.2.0` for version 0.2.0). The release with all installers is made from the tag, and installed copies offer it by themselves.

A fork that wants its own updates changes the addresses in `crates/boxes/src/release.rs` and `crates/gui/ui/update.js`. To try an update before a release, set the environment variable `APP_RELEASES` to an address that answers like GitHub's `releases/latest`.

What you contribute is published under [MIT-0](LICENSE), like the rest.

---

# 한국어

## 문제 알리기
[Issues](../../issues)에 무엇을 했고 어떻게 됐는지, 시스템과 그래픽카드를 적어 주세요. 창에 까닭이 한 줄로 나오니 옮겨 주시되, 사용자 이름, 폴더 경로, 영상 이름은 지워 주세요. 영상에서 하는 말도 적지 마세요.

## 고치기
1. 작은 고침이 아니면 먼저 Issue를 열어 이야기해 주세요. 헛일을 막기 위해서입니다.
2. [Rust](https://rustup.rs)와 [README](README.md#빌드)에 적힌 것을 깝니다. `cargo build`는 전부 빌드하고, `cargo test`는 시험을 돌립니다(Linux와 macOS에서는 Python 3이 필요합니다).
3. 창은 AI나 영상 없이도 볼 수 있습니다(Node.js가 필요합니다). `node crates/gui/dev/preview.mjs`를 돌리고 나오는 주소를 여세요. `#` 뒤에 낱말을 붙이면 다른 화면이 나옵니다. 예: `http://127.0.0.1:7148/#first,missing`. 낱말은 `crates/gui/dev/bridge.js` 맨 위에 있습니다.
4. 코드 지침은 [AGENTS.md](AGENTS.md)에 있습니다.
5. 새 모델은 대개 설명서 파일 하나면 됩니다. 써 보려면 앱 폴더의 `boxes`에 넣습니다(설명서 17장). subdarak에 함께 넣으려면 저장소의 `boxes/`에 더하고 `crates/boxes/src/manual.rs`의 `BUILT_IN`에도 적습니다.
6. 화면이나 동작이 바뀌면 `docs/`의 두 설명서를 함께 고칩니다.

## 판 내기
1. `Cargo.toml`의 `version`을 올리고(여기 한 곳뿐입니다) `cargo check`를 돌려 `Cargo.lock`에도 적습니다. 깔린 프로그램이 번호를 견주므로 같은 번호로 두 번 내지 않습니다.
2. `bundle/release-notes.md` 맨 위에 바뀐 점을 영어와 한국어로 적습니다.
3. 올리고 빌드를 기다린 뒤 꼬리표를 올립니다(0.2.0이면 `v0.2.0`). 꼬리표에서 설치 파일이 든 릴리스가 만들어지고, 깔린 프로그램이 알아서 알려 줍니다.

갈라 나온 저장소에서 따로 업데이트하려면 `crates/boxes/src/release.rs`와 `crates/gui/ui/update.js`의 주소를 바꿉니다. 내기 전에 업데이트를 해 보려면 환경 변수 `APP_RELEASES`에 GitHub의 `releases/latest`처럼 답하는 주소를 넣습니다.

보내 주신 것은 나머지와 똑같이 [MIT-0](LICENSE)으로 공개됩니다.

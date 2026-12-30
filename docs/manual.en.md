# subdarak manual

[한국어](manual.ko.md) · [Back to README](../README.en.md)

**The window and the terminal screen are in Korean only for now.** This manual gives each Korean label with its English meaning, like this: **자막 만들기** (make subtitles).

Two words are used everywhere. **전사** (transcription) writes down what is said, in the spoken language. **번역** (translation) turns that into Korean or English. Each job is done by one **AI 모델** (AI model, "the AI" below). You do not need to know anything about them: left alone, subdarak uses the recommended ones.

## 1. What you need
- A 64-bit PC with Windows, a Debian-based Linux such as Ubuntu 24.04 or newer, or a Mac with Apple Silicon and macOS 13.3 or newer.
- **Minimum: a separate graphics card with 8 GB of memory, or a Mac with 16 GB of memory.** With less, or with only the graphics built into the processor of a PC, subtitles cannot be made.
- Disk space: 7.8 GB for the AI, plus the program.
- Internet for installing, updating and getting the AI. The subtitles are made on your PC. When the window opens, and once a day after that, subdarak asks GitHub whether there is a new version. It sends no information about you, and without internet it simply carries on. Only when you share the work with another PC are pieces of sound and dialogue sent to the PC you chose (section 15).

What is downloaded, and from where:

| What | Size | From |
|---|---|---|
| The installer | | the Releases page of this project |
| AI for 전사 (**여러 언어 전사**, many languages) | 2.5 GB | Hugging Face, `ggml-org/Qwen3-ASR-1.7B-GGUF` |
| AI for 번역 (**정확한 번역**, accurate translation) | 5.3 GB | Hugging Face, `pfnet/plamo-3-translate-8b-GGUF` |

You can choose other AI too (section 12). For languages the recommended translation AI does not know, you need another one (section 5). On Windows the installer may also fetch Microsoft's WebView2 if the PC lacks it. On Linux the package manager also installs `ffmpeg` and graphics libraries.

## 2. Install, update, remove
### Windows
Run the `.exe`. It installs for your user only; the installer speaks Korean. The program is not signed, so Windows may warn you: press "More info" (추가 정보), then "Run anyway" (실행).

### Linux
```
sudo apt install ./subdarak_*.deb
```
Then start **subdarak** from the application menu. For an NVIDIA card, install NVIDIA's driver first.

### macOS
Open the `.dmg` and move subdarak to Applications. The program is not signed, so macOS blocks it. Run this once in Terminal:
```
xattr -dr com.apple.quarantine /Applications/subdarak.app
```
macOS may ask whether subdarak may look for devices on your local network. It is needed for using another PC (section 15).

### A new version
When there is a new version, the top of the window says **subdarak …이 나왔습니다** (subdarak … is out). Press **업데이트** (update): it is downloaded and installed, and the window opens again. Your settings, list and AI stay, and the work goes on. **바뀐 점** (what changed) opens the list of changes in your browser; **나중에** (later) hides the line until the window is started again. Your version is at the very bottom of **설정** (settings).
- On Linux the system asks for an administrator.
- If macOS stops it, allow subdarak under **System Settings > Privacy & Security > App Management** and press the button again. After an update macOS may ask again whether subdarak may use the network or open folders.
- In a terminal: `subdarak-cli update` (on Windows it is in `%LOCALAPPDATA%\subdarak`, on a Mac in `/Applications/subdarak.app/Contents/MacOS`). `subdarak-cli version` prints your version.

You can also install a downloaded file over the old version. The Windows installer replaces it without questions and opens subdarak. On Linux, open the window again after installing. On macOS, quit first (tray icon, **종료**, quit), then replace the app.

### Removing
If you turned on **다른 PC에서 제어** (control from another PC) under **고급 설정** (advanced settings), turn it off first. This removes the automatic start. Removing the program alone does not remove it.
- Windows: remove subdarak in the system's list of installed apps. Tick the box for deleting the app data to delete settings and AI too.
- Linux: quit with `subdarak-cli quit`, run `sudo apt remove subdarak`, then delete `~/.local/share/subdarak`. If you ever turned on **다른 PC에서 제어**, the setting that keeps your services running after you log out (linger) stays on; if nothing else needs it, turn it off with `loginctl disable-linger`.
- macOS: quit, move the app to the Trash, then delete `~/Library/Application Support/subdarak`.

If you changed the **모델 폴더** (model folder), delete the AI files in that folder yourself. Subtitle files next to your videos are never removed.

## 3. First start and getting the AI
Open subdarak. It says **영상이 있는 폴더를 고르세요** (choose the folder with your videos). Press **폴더 고르기** (choose a folder) to add it (section 4), tick films and press **자막 만들기** (make subtitles, section 5).

The first time there is no AI yet, so subdarak asks once.

![The question before the AI is downloaded](question.png)

The window says that the AI must be downloaded, lists what is needed with its size, maker and licence, and estimates 10 minutes on a 100 Mbit line. Press **받고 시작** (download and start). This happens only once, and the work starts by itself when the download is done.

- During the download a bar at the top shows **AI를 받는 중** (downloading the AI) and the time left. Films show **AI를 받으면 시작합니다** (starts when the AI is here). You can order more films meanwhile.
- **그만두기** (stop) stops and deletes the half-received files. **받기** (download) in the same bar starts again.
- If you quit subdarak during the download, it continues at the next start. If the internet drops, it goes on by itself when the line is back.
- If it fails, the bar shows **AI를 받지 못했습니다** (the AI could not be downloaded) and the reason. Press **다시 받기** (download again).
- If the disk is too full, you are told before the download starts: **자리가 모자랍니다** (not enough space). Press **다른 디스크 고르기** (choose another disk), pick a folder, press **이 위치로 바꾸기** (use this place), then press **자막 만들기** again.

### A PC that cannot make subtitles
If the graphics card is too small, you see **자막을 만들 수 없는 PC입니다** (subtitles cannot be made on this PC) with the reason, and **자막 만들기** cannot be pressed. If it says no card was found although you have one, install the graphics card driver; the message changes by itself within about a minute. Such a PC can still give work to another PC (section 15).

## 4. Adding folders
Press **폴더 고르기** (choose a folder) on the first screen, or **폴더 더하기** (add a folder) on the left. Go from a disk down to your folder and press **이 폴더 더하기** (add this folder). **위로** (up) goes back and **취소** (cancel) leaves.

Videos in subfolders belong to the folder. Hidden files are not shown. These video types are known: mkv, mp4, m4v, avi, mov, wmv, ts, m2ts, mts, tp, webm, flv, mpg, mpeg, vob, rm, rmvb, asf, 3gp, ogm, divx.

## 5. Making subtitles
![The folder screen with four films chosen](folder.png)

Click a folder on the left. Each film shows whether it has subtitles: **자막 있음** (has subtitles in the language you translate into), **다른 말 자막만 있음** (only in another language).

1. Tick films or subfolders. Tick nothing to take the **폴더 전체** (whole folder). **모두 고르기** (select all) and **선택 해제** (clear) help.
2. Choose **전사와 번역** (both), **전사만** (transcribe only) or **번역만** (translate only).
3. Leave **영상에서 쓰는 말** (spoken language) at **자동** (automatic). If your films are always in one language, set **영상에서 쓰는 말** in **설정** (settings) and the folder page starts with it.
4. **번역할 말** (translate into) is **한국어** (Korean) or **영어** (English).
5. Press **자막 만들기** (make subtitles).

You can change the AI at **전사 (말을 글로)** (transcription) and **번역** (translation). One marked **받기** with a size has to be downloaded. The new choice takes effect when you press **자막 만들기**, and it also applies to films already in the list. If it has to be downloaded first, the work in progress waits too.

### The spoken language
- 30 languages are understood: Japanese, English, Chinese, Korean, Cantonese, Greek, Dutch, Danish, German, Russian, Romanian, Macedonian, Malay, Vietnamese, Swedish, Spanish, Arabic, Italian, Indonesian, Czech, Thai, Turkish, Persian, Portuguese, Polish, French, Finnish, Filipino, Hungarian and Hindi. The window lists them by their Korean names.
- The recommended translation AI (**정확한 번역**, accurate translation) translates 20 of them into Korean or English: Japanese, English, Chinese, Korean, Dutch, German, Russian, Malay, Vietnamese, Spanish, Arabic, Italian, Indonesian, Thai, Persian, Polish, French, Filipino, Hungarian and Hindi. **빠른 번역** (fast translation) knows the same ones.
- The other 10 (Cantonese, Greek, Danish, Romanian, Macedonian, Swedish, Czech, Turkish, Portuguese and Finnish) need **지시를 따르는 번역** (translation that follows instructions). It translates all 30.
- **자동** listens to a few places of the film and takes the language with the most words. Some films start with an advertisement in another language, so the first 2 minutes count only when there is no speech after them. The result is shown like **일본어(자동)** (Japanese, automatic). A film with mixed languages is written down in one of them.
- If it got it wrong, choose the language yourself, tick **이미 된 것도 다시** (do finished ones again) and press **자막 만들기**.
- **정확한 전사** (accurate transcription) knows 14: Japanese, English, Chinese, Korean, Greek, Dutch, German, Vietnamese, Spanish, Arabic, Italian, Portuguese, Polish and French. Here you choose the spoken language yourself, so it has no **자동**. Even when **영상에서 쓰는 말** is set to **자동**, the list shows **일본어** (Japanese) first: check it before ordering.
- Which transcription AI to choose: **정확한 전사** for films in one of those 14 languages when you choose the language yourself; **여러 언어 전사** for **자동** and for other languages.
- Short cut-off speech is easily misheard, so neighbouring pieces are joined, heard once more, and that text is divided back into the original lines.
- If a film has several sound tracks, the one in the language you chose is used. With **자동**, or when there is none in that language, it is the track marked as default. Commentary and audio description come last.
- Songs marked with ♪ and lines of signs only are left out of the subtitles.
- A line in which the AI repeats itself endlessly is asked again, and the repeats are cut short if it happens again. In the transcript, anything repeated six or more times in a row is cut to four.

### What is left out
- With translation included, films that already have a subtitle in the target language are skipped.
- With **전사만**, a film that already has a subtitle in the spoken language ends there. With **자동**, it listens first to find the language.
- When translating, a subtitle in the original language next to the film is translated instead of listening. With **자동**, any subtitle not in the target language counts as the original; if there are several, English is taken last. If that subtitle is in a language the translation AI does not know (section 5), the result is nonsense: change to **지시를 따르는 번역**. To make it from the sound instead, choose the language or tick **이미 된 것도 다시**.
- **번역만** on a film without such a subtitle ends in **전사가 먼저 필요합니다** (transcription is needed first).
- If the spoken language is the target language, only the subtitle in that language is made.

Tick **이미 된 것도 다시** to make finished ones anew.

## 6. Subtitle files
The subtitles are made by generative AI and can be wrong. Use it only for videos you have the right to watch. Publishing or sharing the subtitles without the rights holder's permission can infringe copyright.

They appear next to the video, named after it. The translation is `film.srt`, without a language mark (players open it by themselves); subtitles in the spoken language carry the mark, such as `film.ja.srt`. Each file is written when that step of the film is complete.

The translation is laid out for reading. A sentence cut into short pieces becomes one subtitle, a line longer than about 20 Korean or 40 Latin characters is broken into two, and what does not fit into two lines becomes several subtitles. A short subtitle stays for at least one second if there is room after it. Subtitles in the spoken language are neither joined nor split.

If a subtitle with the same language is already there, the old one is renamed by adding `.이전` (previous), for example `film.srt.이전`. Only one previous copy is kept. A translation made earlier as `film.ko.srt` counts as done; if you make it again, the new one is `film.srt` and the old one becomes `film.ko.srt.이전`.

If `film.srt` holds another language (Korean, Japanese or English), it is renamed to that language, such as `film.ja.srt`, before the new translation is written. If the language cannot be told, it becomes `film.und.srt`, which is read as the spoken-language subtitle when there is none for the language you chose. If that name is taken, it becomes `film.srt.이전`.

How existing subtitles are read:
- `film.srt` without a language mark: if it is mostly Korean it counts as Korean, and if it has many common English words, as English. In the language you translate into, it counts as already translated. Other text is taken to be in the spoken language you chose (with **자동**, a subtitle of unknown language), and is translated as such. Check this if the file is in another language.
- `.smi`: counted as Korean subtitles. They are not read.
- `.ass`, `.ssa`: counted as Korean subtitles if there is Korean in the dialogue. They are not used as the original for a translation.

## 7. Pause, resume, first, cancel
![The list of work](queue.png)

**하는 일** (work) on the left lists what is left, in the order it will be done, one film at a time (one per PC if you turn on **일을 나눌 PC**, section 15).
- **일시정지** (pause) and **이어서** (resume) on a film. **묶음** (batch) buttons act on everything ordered together.
- **먼저** (first) moves it to the top.
- **취소** (cancel) takes it off the list. Finished subtitle files stay. If you order it again within 30 days of the last work on it, it continues where it was.
- **모두 일시정지** (pause all) and **이어서** at the bottom act on everything.

**최근에 만든 자막** (recently made) below the list holds up to 20 finished films, newest first. **탐색기에서 보기** (show in Explorer, section 11) opens the folder with the film selected.

The small piece in progress is finished first; if that takes over 10 seconds it is dropped and done again later.

On Windows, when another program such as a game uses the graphics card heavily (30% or more for over 10 seconds), subdarak rests by itself. The AI leaves the graphics memory and **다른 프로그램이 그래픽카드를 쓰는 동안 쉽니다** (resting while another program uses the graphics card) is shown. It goes on once that program is closed or has hardly used the card for a minute; press **이어서** to go on at once. On Linux and macOS, press **모두 일시정지** before a game and **이어서** afterwards. Only that PC's graphics card rests, so the PCs sharing the work (section 15) go on meanwhile.

While there is work, subdarak keeps the PC from going to sleep.

## 8. Closing the window and the tray
Closing the window does not stop the work. subdarak goes to the tray (menu bar on a Mac). To open it again, choose **열기** (open) in the icon's menu (on Windows, clicking the icon is enough). The menu has **열기** (open), **모두 일시정지** / **모두 이어서** (pause or resume all) and **종료** (quit, stops the work). The tray always acts on this PC.

When everything you ordered is finished while the window is closed, a notification says **자막을 다 만들었습니다** (all subtitles are made). If some films had problems, it says how many.

Some Linux desktops have no tray. There the window really closes, but the work goes on in the background, and there is no notification. To stop it, run `subdarak-cli quit`.

## 9. After a restart or a missing disk
The list and the progress are saved. Open subdarak and it goes on where it was. What you paused stays paused. If it had stopped because of a problem, it starts paused: press **이어서**.

subdarak starts by itself only when **다른 PC에서 제어** is on (section 15).

If a disk is missing you see **디스크가 연결되지 않았습니다** (the disk is not connected) and everything stops. When the disk is back, the work continues by itself. An empty folder counts as a missing disk.

## 10. Damaged films
Where the sound is broken, subdarak skips it and keeps the timing. If more than one minute is lost, the film stays under 문제 with one of these sentences. The subtitles are made in both cases.

- **자막은 만들었습니다. 소리가 없거나 깨져 4분은 비어 있습니다 (25분, 109분)**: subtitles are made. 4 minutes are empty because the sound is missing or broken, at minute 25 and minute 109. **외 N곳** means N more places.
- **영상이 많이 깨져 있습니다. 148분 가운데 30분만 읽었습니다**: the film is badly damaged. Only 30 of 148 minutes could be read.

Press **목록에서 빼기** (remove from the list) when you have read it.

## 11. The problems list
**문제** (problems) appears on the left when something went wrong with a film. The others go on. The films are in two groups, and each shows its name, the reason and the folder it is in.

- **자막을 다 만들지 못한 영상** (subtitles not finished): read the reason, then press **다시 시도** (try again) or **목록에서 빼기** (remove from the list). If the language could not be recognised, choose it and press **이 말로 다시** (again in this language).
- **자막은 만들었지만 빈 곳이 있는 영상** (subtitles made, with gaps): read the reason, then press **목록에서 빼기**. Either the sound was broken (section 10), or the translation AI gave no answer for some lines, shown like **번역하지 못한 대사가 3줄 있습니다 (12분, 35분)** (3 lines could not be translated, at minutes 12 and 35). Those lines are missing from the subtitles.

**탐색기에서 보기** (show in Explorer; **Finder에서 보기** on macOS, **폴더에서 보기**, show in folder, on Linux) opens the folder with the film selected. The button is not there while you control another PC. **목록에서 빼기** (take off the list) deletes neither the film nor its subtitles.

## 12. Settings (**설정**)
### AI models (**AI 모델**)
![The AI models in the settings](models.png)

| AI | Size | Graphics memory | When |
|---|---|---|---|
| **여러 언어 전사 (권장)**, many-language transcription (recommended) | 2.5 GB | 8 GB or more | 30 languages |
| **정확한 전사**, accurate transcription | 2.3 GB | 8 GB or more | The most accurate. For films in one of 14 languages when you choose the language (section 5) |
| **정확한 번역 (권장)**, accurate translation (recommended) | 5.3 GB | 8 GB or more | Translates best. 20 languages (section 5) |
| **빠른 번역**, fast translation | 3.1 GB | 8 GB or more | Finishes sooner and is a little less accurate. 20 languages |
| **지시를 따르는 번역**, translation that follows instructions | 5.8 GB | 8 GB or more | Follows the tone written in 번역 지시. 30 languages |
| **지시를 따르는 번역 (큰 것)**, the same, larger | 9.8 GB | 12 GB or more (too big for a 16 GB Mac) | As above, the larger one |

Choose **여러 언어 전사** for **자동** and for languages **정확한 전사** does not know. **정확한 전사** is Cohere Transcribe by Cohere, under Apache-2.0.

**정확한 번역** and **빠른 번역** are PLaMo 3 Translate by Preferred Networks (Built with PLaMo), under the PLaMo Community License. Personal (non-profit) and academic use is free. For business (also inside a company only) or profit, individuals too must register with the maker first. If you or any affiliate had revenue or sales above 1 billion yen in the most recent fiscal year, a separate commercial licence is needed. If you are under 18 and not yet of age in your country, a legal guardian must consent. The full terms are in the [PLaMo Community License](https://plamo.preferredai.jp/info/plamo-community-license-en). The two translation AI that follow instructions are under Apache-2.0.

- **받기** (download): only downloads. When done it shows **받아 둠** (downloaded).
- **쓰기** (use): switches to this AI. The one in use shows **쓰는 중** (in use).
- **지우기** (delete): deletes at once, without asking. You can download it again.
- **자세히** (details): maker, licence, address, file names.
- One marked **이 그래픽카드에는 큽니다** (too big for this graphics card) cannot be chosen.

With **다른 번역 AI 쓰기** (use another translation AI), below the translation cards, you add a GGUF model from Hugging Face yourself. Type the model's name (`Qwen/Qwen3-8B-GGUF`, or `Qwen/Qwen3-8B-GGUF:Q4_K_M` to set the quantization), its address, or the name of a `.gguf` file already in the model folder, and press **받고 쓰기** (download and use). subdarak picks a file that fits the graphics card, makes a card, switches to that AI and downloads it. If it cannot, the reason appears below the box. **지우기** on a card you added removes the downloaded file and the card (one added by file name loses only the card). This is for translation only: a transcription AI cannot be added this way.

A PC that shares the work (section 15) translates with the AI chosen on that PC, so to use the same AI, add and choose it there too.

When the graphics memory has room, the transcription AI and the translation AI stay loaded together, so no time goes into swapping them. Otherwise they are loaded one at a time.

### Other settings
- **처음 보이는 번역할 말**: the target language shown first. **영상에서 쓰는 말**: see section 5.
- **게임을 하는 동안 쉬기** (rest while a game runs; Windows only, on at first): section 7.
- **폴더** (folders): **위치 바꾸기** (point to a new place, for example after a drive letter changed), **빼기** (remove: its films leave the list, nothing is deleted), **폴더 더하기**.

### Advanced settings (**고급 설정**)
At the bottom, closed until you click it. Nothing here needs changing.
- **번역 지시** (translation instructions): the text that tells the translating AI what tone to use. It exists only with **지시를 따르는 번역** and with an AI you added by name. **정확한 번역** and **빠른 번역** take no instructions, so a text you saved is not used with them. After **저장** (save) it applies from the next lines translated. **기본으로 되돌리기** restores the default. From Japanese to Korean, subdarak tries to keep lines polite or casual (존댓말 or 반말) as in the original when that is clear there, whatever is written here.
- **여러 PC 쓰기** (using several PCs): section 15.
- **파일 위치** (file locations): **모델 폴더** (where the AI is kept: **고르기** to choose, or type it and press **저장**; changing it moves the AI files in it, also those you put there yourself, to the new folder, and it cannot be changed during a download or a move), **엔진** (engine, the `llama-server` program) and **ffmpeg** (leave empty to find them automatically).

## 13. Frequent problems
| Message | What it means and what to do |
|---|---|
| `자막을 만들 수 없는 PC입니다` | The graphics card is too small or has no driver (section 3). |
| `인터넷에 연결하지 못했습니다` | No internet. Check it; the download goes on by itself when it is back. If it appears below the **다른 번역 AI 쓰기** box, press **받고 쓰기** again. |
| `자리가 모자랍니다. …` | No room for the AI. Free some space or choose another disk. |
| `디스크에 자리가 없습니다`, `디스크 공간이 부족합니다` | The disk is full. Free some space. |
| `모델 저장소를 열 수 없습니다` | The download site refuses the file. Press **다시 받기** later. |
| `모델 파일이 없음: …` | An AI file is not in the model folder. Press **받기** or check the folder. |
| `그래픽카드 메모리가 모자랍니다. …` | Choose a smaller AI, or close games and other AI programs, then press **이어서**. |
| `자막을 만드는 프로그램이 켜지지 않습니다. …` | The AI could not be loaded. Close programs that use the graphics card, press **이어서**; if that does not help, reinstall. Details are in `engine-listen.log` (transcription) and `engine-translate.log` (translation). |
| `엔진 llama-server… 을 찾지 못함: …` | The engine is missing. Reinstall, or set **엔진**. |
| `5분 동안 답이 없음`, `엔진이 답하지 않음` | The engine is restarted by itself; after three failures the film goes to 문제. |
| `ffmpeg 를 찾을 수 없습니다: …` | ffmpeg is missing. Install it, or set **ffmpeg**. |
| `디스크에 쓸 수 없습니다: …` | The disk is read-only. |
| `어느 말인지 알아내지 못했습니다` | The language could not be told. In **문제**, choose the language and press **이 말로 다시** (again in this language). In the terminal screen, order the film again and choose the language. |
| `지금 고른 전사 AI로는 이 영상을 받아 적을 수 없습니다. …` | Switch to **여러 언어 전사** and press **다시 시도**. |
| `지금 고른 전사 AI는 어느 말인지 알아내지 못합니다. …` | Order the film again with the spoken language chosen, or switch to **여러 언어 전사** and press **다시 시도**. |
| `고른 전사 AI는 그 말을 알아듣지 못합니다` | Choose another transcription AI or another language. |
| `지금 고른 번역 AI는 이 영상의 말을 모릅니다. …` | The chosen translation AI does not know the film's language. Switch to **지시를 따르는 번역** and press **다시 시도**; if it appeared when ordering, switch and press **자막 만들기**. |
| `이 말은 번역할 수 없습니다` | The chosen translation AI cannot translate into that language. Choose another one or 전사만. |
| `영상의 말과 번역할 말이 같습니다` | Choose a different target, or 전사만. |
| `소리가 없는 영상입니다` | The video has no sound. |
| `말소리가 없습니다` | No speech was heard. |
| `영상 파일을 읽을 수 없습니다. …` | The video file may be damaged. Check it in a player. |
| `이 소리 형식을 읽을 디코더가 없습니다` | ffmpeg cannot read this kind of sound. |
| `새로 할 영상이 없습니다` | Everything chosen is done or already listed. Tick **이미 된 것도 다시**. |
| `…편은 아직 …로 번역하는 중이라 뺐습니다` | Those films are being translated into the other language. Order again when done. |
| `스위치는 바꿨지만 관리자 실행이 허용되지 않았습니다` | Windows: the administrator question was refused. Turn the switch off and on and allow it. |
| `관리자 허용을 받지 못해 업데이트하지 않았습니다` | You refused the system's administrator question. Press **업데이트** again and allow it. |
| `macOS가 막았습니다. …` | Allow subdarak under **System Settings > Privacy & Security > App Management**, then press **업데이트** again (section 2). |
| `두 PC의 subdarak 판이 달라 연결할 수 없습니다. …` | The two PCs have versions that do not fit together. Update both (section 2). |
| `연결한 PC의 subdarak이 …` | The two PCs have different versions. Update the PC that is named: `그 PC` is the other one, `이 PC` is yours. Everything else keeps working. |
| `subdarak이 꺼졌습니다` | The program doing the work on this PC has stopped. Press **다시 켜기** (start again); the work continues. |
| `subdarak에 연결하지 못했습니다`, `disconnected` | The program doing the work did not start, or the other PC cannot be reached. Press **다시 연결** (reconnect) or restart subdarak on that PC. |

## 14. Where the files are, and resetting
The app folder:
- Windows: `%LOCALAPPDATA%\subdarak`
- Linux: `~/.local/share/subdarak` (or under `XDG_DATA_HOME`)
- macOS: `~/Library/Application Support/subdarak`

| Name | What it holds |
|---|---|
| `settings.json` | settings, folders, translation instructions, allowed PCs |
| `queue.json`, `work/` | the list and the progress |
| `models/` | the AI (unless you chose another folder) |
| `boxes/` | your own description files |
| `update/` | the last installer that was downloaded; you may delete it |
| `core.log`, `engine-listen.log`, `engine-translate.log` | logs; they start over each time |
| `pcs.json`, `device`, `key` | other PCs you connected to, this PC's number, this PC's number for being recognised by PCs that allowed it |

To start fresh: turn off 다른 PC에서 제어, quit (**종료**), then delete `settings.json`, `queue.json`, `work`, `pcs.json`, `device` and `key`. Keep `models` to avoid downloading again.

## 15. Advanced: using several PCs
Skip this if you use one PC. Say PC **B** does the work and you sit at PC **A**. Both run subdarak. **This is not encrypted. Use it in your home network only.**

1. On B, open **설정 > 고급 설정** and tick **다른 PC에서 제어**. **포트** (port) 45831 appears. On Windows, allow the administrator question: it sets up the firewall rule and the automatic start.
2. On A, open **설정 > 고급 설정**. If B appears under **다른 PC 다루기** (handle another PC), click it. If not, type its address in **주소 또는 주소:포트** (address or address:port) and press **연결** (connect). On a PC that cannot make subtitles, **고급 설정 열기** on the first screen leads there too.
3. A shows a four-digit number. The same number is at the top of B's subdarak window. If they match, press **허용** (allow) on B. This is asked once. If B's window was closed to the tray, B shows a notification; if there is no window at all, open subdarak on B.

After that A shows B's folders, list and settings. Subtitles are made by B with B's AI, next to B's videos.
- A connected PC is listed at the top left on A, together with **이 PC** (this PC). **허용 대기** means waiting to be allowed; **disconnected** means it cannot be reached.
- **×** on A removes B from A's list. On B, **빼기** (remove) under **고급 설정 > 허용한 기기** (allowed devices) forgets A.
- The switch for 다른 PC에서 제어 can only be changed on the PC itself. Updating is also done on the PC itself.
- PCs with different versions can usually work together. If they do not fit, the window says which PC to update.
- A PC you allowed can change this PC's settings, even which programs it runs. Allow only PCs you trust.
- The window opens the other PC you used last when it starts. Click **이 PC** to see your own. Opening the window continues this PC's work even while it shows another PC.
- A PC with 다른 PC에서 제어 on starts subdarak by itself: on Windows and Linux when the PC starts, on a Mac when you log in. On Windows, folders on a network drive (NAS) cannot be opened when started this way. When started this way under an account that is not an administrator, it does not rest by itself for a game: press **모두 일시정지** before a game and **이어서** afterwards.
- On Linux, if a firewall is on, open TCP and UDP port 45831. If the port is taken, another number is shown.

### 일을 나눌 PC (PCs to share the work)
Two PCs are enough: **B** has the films and **C** lends its graphics card. Both need a graphics card. B works on one film and hands another to C. C only listens and translates; B reads the videos and writes the subtitle files. A single remaining film is not split.

1. On C, turn on **다른 PC에서 제어**, and download both the transcription AI and the translation AI that C uses.
2. On B, tick C under **설정 > 고급 설정 > 일을 나눌 PC**. The list has the PCs this window has connected to and those found on the same network. While you look at B from A's window, A cannot be chosen.
3. The first time, a four-digit number is shown. If C's window shows the same number, press **허용** there. It is not asked if C already allowed B's window.

- The state is shown beside C's name.
  - **허용을 기다립니다** (waiting to be allowed): check that C's window shows the same number and press **허용** there.
  - **연결되지 않습니다** (cannot connect): check that C is on and that **다른 PC에서 제어** is on there.
  - **그 PC가 쉬고 있거나 자기 일을 합니다** (that PC is resting or busy with its own work): leave it. If you paused C, press **이어서** on C.
  - **그 PC에 쓸 AI가 없거나 자막을 만들 수 없는 PC입니다** (no AI to use there, or it cannot make subtitles): download the transcription and translation AI on C.
  - **그 PC의 전사 AI로는 이 영상을 할 수 없습니다** (its transcription AI cannot do this film): B does that film. For C to take it too, choose **여러 언어 전사** (many languages) as C's transcription AI.
  - **이 창의 subdarak이 옛 판이라 상태를 알 수 없습니다** (this window is too old to know the state): update the PC you are sitting at.
  - **두 PC의 subdarak 판이 달라 연결할 수 없습니다** (the versions do not fit together): update both B and C.
  - **도울 수 있습니다** (ready to help), **돕는 중** (helping): nothing to do.
- While C helps, a line at the bottom shows C's film and progress, and C shows **…의 영상을 돕는 중** (helping with …'s films).
- To stop sharing, untick C on B or turn off **다른 PC에서 제어** on C. **빼기** on C alone makes B ask to connect again.
- C's own work always comes first. It takes nothing while it has work of its own, is paused, or rests because of a game. If C goes off midway, B goes on from the saved point.
- C uses the AI chosen on C, and B's **번역 지시** (when C's translation AI follows instructions). A film in a language C's translation AI does not know is done by B, but C stands idle meanwhile, so use the same translation AI on both PCs. If C's transcription AI does not know a film's language, B does that film and C takes the next one. For films ordered with **자동** (automatic), C needs **여러 언어 전사**.
- C does not go to sleep while helping. A sleeping or switched-off C is not woken.
- For 2 minutes after its last help, C keeps the AI in its graphics memory and does not go to sleep.
- Only B reads the videos, so with large films on a slow disk it does not get much faster.

## 16. Advanced: the terminal screen
The same work without a window. Run `subdarak-cli` for this PC, or `subdarak-cli <address>` for another PC.
- Linux: `subdarak-cli`
- macOS: `/Applications/subdarak.app/Contents/MacOS/subdarak-cli`
- Windows: `%LOCALAPPDATA%\subdarak\subdarak-cli.exe`

| Where | Keys |
|---|---|
| Everywhere | `↑` `↓` `PageUp` `PageDown` `Home` `End` move, `q` close the screen (work goes on), `m` download the AI or stop, `y` allow a connection |
| Work list | `p` pause, `r` resume, `c` cancel, `f` first, `t` try again, `s` remove from list, `Tab` one film or its batch |
| Work list | `Space` pause or resume all, `a` choose videos, `o` settings, `Ctrl+Q` quit completely |
| Choosing videos | `Enter` open or order, `Space` tick, `a` order the ticked ones or the whole folder (or add this folder), `n` add a folder, `←` up, `Esc` back |
| Order box | `↑` `↓` line, `←` `→` change, `Enter` order, `Esc` close |
| Settings | `←` `→` change, `d` remove the folder, `Esc` back |

The terminal screen does not ask before downloading: ordering fetches the missing AI and then starts. Its settings change the first-shown language, the spoken language, the two AI and the remote switch, and remove folders. The translation instructions can only be seen. PCs to share the work are turned on in the window; the terminal screen only shows their state. The keys also work with the Korean keyboard layout on.

## 17. Advanced: your own AI description files
Each AI is described by a small text file. Create a `boxes` folder inside the app folder (section 14) and put `name.toml` there: it appears as a card in the settings; if it does not show **쓰는 중** (in use), press **쓰기** (use) there. A file with the name of a built-in one (`listen-many`, `listen-cohere`, `translate-plamo-8b`, `translate-plamo-2b`, `translate-9b-q8`, `translate-9b-q4`) replaces it. Restart subdarak after editing a file that is in use.

Example, `boxes/my-translator.toml`:

```toml
kind = "translate"           # "translate" or "listen"
title = "My translator"      # name shown on screen
card_gb = 8                  # graphics memory (GB) needed
memory_gb = 5.3              # graphics memory it uses (GB); with it, it can stay loaded beside the other AI
model = "my-model.gguf"      # a file you put in the model folder
parallel = 1                 # requests at the same time
context = 8192
max_tokens = 2048            # longest answer
targets = ["ko", "en"]       # languages you can translate into
batch = 30                   # lines sent at once
temperature = 0.0
seed = 42
top_k = 20
top_p = 0.95
# The tone. Your own text in "번역 지시" replaces this.
style = '''
Use natural spoken {target_language}.'''
# The answer must be "<1> text", "<2> text" ... one line each.
prompt = '''
Translate from {source_language} to {target_language}. Output translations only.
{style}
Keep every <N> tag, one line per tag.
{source_text}'''

[languages]                  # code = name the model knows
auto = "the original language"  # subtitles of unknown language
ja = "Japanese"
en = "English"
ko = "Korean"
```

To have subdarak download a model, write `model = { repo = "owner/name", file = "x.gguf", size = 123 }` (Hugging Face, size in bytes). `about`, `maker`, `licence`, `page` and `recommended` can be given too. All built-in files, including the transcription ones, are in [`boxes/`](../boxes).

A translation model that takes no instructions has no `{style}` in its `prompt`; then **번역 지시** is not used. A translation AI can have `stop = ["..."]` (the answer ends at this text) and, when the chat template inside the model file must be replaced, `chat_template = '...'` (the engine's `--chat-template`), both above `[languages]`. Example: [`boxes/translate-plamo-8b.toml`](../boxes/translate-plamo-8b.toml).

A transcription AI's file can have `system` (a message sent before the sound), `answer_start` (how the answer begins) and `text_marker` (the text follows this mark), all above `[languages]` and all optional. `{language}` in `system` and `answer_start` is the name from `[languages]`. Without `answer_start` the beginning of the answer is not set, and without `text_marker` the whole answer is the text. A transcription AI with no `auto` in `[languages]` does not offer **자동**; `auto` needs `{language}` in `answer_start`. Example: [`boxes/listen-cohere.toml`](../boxes/listen-cohere.toml).

With `join = { gap = 1.0, most = 20.0 }` above `[languages]` in a transcription AI's file, pieces at most `gap` seconds apart are joined up to `most` seconds and heard once more; without it, each piece is heard only once.

With `[levels]` (`casual`, `polite`), after translating Japanese to Korean, only the lines whose speech level clearly differs from the original are asked once more. `casual` is the prompt that turns them into 반말 and `polite` the one for 존댓말; the lines go into `{source_text}`.

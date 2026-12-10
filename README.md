<p align="center">
  <img src="assets/AppIcon.png" width="128" height="128" alt="Diktation icon">
</p>

<h1 align="center">Diktation</h1>

<p align="center">
  <b>Speak naturally, Diktation writes.</b><br>
  Private, offline voice dictation for macOS. Hold a key, talk, let go: your words appear where your cursor is.
</p>

<p align="center">
  <a href="https://github.com/Senooy/Diktation/releases/latest"><b>Download for Mac</b></a> ·
  <a href="README.fr.md">Lire en français</a>
</p>

<p align="center">
  <img src="assets/screenshots/welcome-en.png" width="746" alt="Diktation welcome screen">
</p>

---

Diktation is a free, open-source alternative to subscription dictation apps. Speech recognition runs **entirely on your Mac** with **Cohere Transcribe 2** on the Apple Silicon GPU via **MLX FP16** (Metal). No account, no cloud, no subscription, no telemetry. Your voice and your text never leave the machine.

## Features

- **Hold to dictate, anywhere.** Hold <kbd>fn</kbd> in any app, speak, release: the text is pasted at your cursor. A sentence comes back in well under a second on Apple silicon.
- **Hands-free mode.** Double-tap <kbd>fn</kbd> to keep listening without holding the key; press it again to finish. <kbd>esc</kbd> cancels.
- **Clean text.** Punctuation and capitals from the model, filler words (“um”, “euh”) removed, voice commands such as “new line” and “new paragraph”.
- **Style per app** *(Apple Intelligence, on device)*. Emails come out polished, work chats neutral, personal messages casual. Pick the tone for each category, or keep the raw dictation.
- **Command mode** *(Apple Intelligence, on device)*. Select text, hold <kbd>fn</kbd> + <kbd>⌃</kbd> and say what to do: “make it more polite”, “translate to English”, “turn this into a list”. With nothing selected, Diktation writes what you ask for.
- **Personal dictionary.** Names, brands and jargon are given to the model before each dictation so it spells them right, plus automatic corrections for words it always gets wrong.
- **Voice shortcuts.** Say “my email address” and Diktation types it. Same for signatures, links, canned replies.
- **History.** Every dictation is kept locally, searchable, with the audio for re-transcription. Optional auto-delete after 24 hours. <kbd>⌃</kbd><kbd>⌘</kbd><kbd>V</kbd> pastes the last one again.
- **A small floating pill** shows the app you're dictating into and a live waveform, then gets out of the way.
- **English and French interface**, following your Mac's language. Dictation itself works in many languages (English, French, Spanish, German, Italian, Arabic, auto-detect…).

## Meeting workspace

The **Meetings** sidebar opens a dedicated workspace: choose in-person microphone recording or video-call microphone + Mac audio, read provisional text in 5-second passages, and take personal notes alongside it. Finishing the recording produces a timestamped speaker transcript. Names can be assigned manually, notes are saved automatically, and the whole document can be copied or exported as Markdown. Meetings keep their own audio and history. Video-call mode requests macOS screen/system-audio permission and includes other apps’ audio; use headphones to avoid echo. [Usage and validation notes](docs/mode-reunion.md).

## Speaker analysis and decoding speed

Cohere Transcribe 2 runs natively in FP16 on the Apple Silicon GPU via MLX, decoding dictation in tens of milliseconds and batch-decoding diarized meeting turns in parallel. Settings also includes two downloadable speaker models (~47 MB) for local diarization. Keep audio enabled, then use the speakers menu on a history entry (or the Meetings workspace) to detect voices automatically or specify their count. Results include timestamps and a separate copy action; the original dictation is preserved. Speaker numbers belong to one recording, not to named identities across recordings. Overlapping speech is flagged but not separated into audio tracks.

See the [validation notes and measured limits](docs/transcription-et-intervenants.md) for reproducible commands and latency results.

## Requirements

- A Mac with **Apple silicon** (M1 or later).
- **macOS 14 Sonoma** or later. Style per app and command mode need **macOS 26** with Apple Intelligence turned on; everything else works without it.
- About **1 GB** of free space for the recommended **Cohere Transcribe 2 Nano** model (~4.3 GB for **Cohere Transcribe 2**).

## Install

1. Download `Diktation-<version>.dmg` from the [latest release](https://github.com/Senooy/Diktation/releases/latest).
2. Open it and drag **Diktation** to **Applications**. The app is signed and notarized by Apple.
3. Launch it. The welcome screens walk you through everything:
   - download the transcription model (with progress, resumable),
   - allow the **microphone**,
   - allow **Accessibility** (needed for the global shortcut and for pasting into other apps),
   - check your shortcut, then try your first dictation.

<p align="center"><img src="assets/screenshots/model-en.png" width="620" alt="Choosing and downloading the transcription model"></p>

> **Tip:** if pressing <kbd>fn</kbd> also opens the emoji picker or Apple's dictation, set **System Settings → Keyboard → “Press 🌐 key to” → “Do Nothing”**, or choose another shortcut in Diktation's settings (any modifier combination, e.g. right <kbd>⌥</kbd>).

## Using it

| Gesture | What happens |
|---|---|
| Hold <kbd>fn</kbd> | Listen; release to transcribe and paste |
| Double-tap <kbd>fn</kbd> | Hands-free; tap again to finish |
| <kbd>esc</kbd> while listening | Cancel |
| Hold <kbd>fn</kbd> + <kbd>⌃</kbd> | Command mode on the selected text |
| <kbd>⌃</kbd> <kbd>⌘</kbd> <kbd>V</kbd> | Paste the last dictation again |
| Say “new line” / “new paragraph” | Line or paragraph break |

The menu bar icon gives quick access to the window, the last dictation and Quit. Closing the window moves Diktation to the menu bar: it leaves the Dock and the shortcut stays active. Reopen it from the menu bar icon or by launching the app again.

## Privacy

- The microphone stays active during dictation and for up to 10 seconds afterward to reduce latency between recordings. A 300 ms pre-roll is kept in memory during that period; the stream then pauses.
- Transcription runs locally with **Cohere Transcribe 2** on MLX (Apple Silicon GPU). Style and command mode use Apple's on-device foundation model through the FoundationModels framework.
- Network access checks and downloads app updates through GitHub Releases, and downloads models with SHA-256 verification from the official [CohereLabs repositories on Hugging Face](https://huggingface.co/CohereLabs) and speaker diarization models from [sherpa-onnx releases on GitHub](https://github.com/k2-fsa/sherpa-onnx/releases). Transcription and speaker analysis run locally.
- History, audio and settings live in `~/Library/Application Support/Diktation`. Delete that folder to erase everything.

## Models

Pick and download models in **Settings → Transcription model** (or during the first run). Diktation focuses exclusively on **Cohere Transcribe 2** accelerated in FP16 on the Apple Silicon GPU via MLX, with fused Metal kernels, pre-allocated KV cache, adaptive VAD, and GPU batch decoding. Times below are measured on an M5 Pro, model loaded.

| Model | Download | RAM | Languages | 7 s dictation | 4m17s meeting | Notes |
|---|---|---|---|---|---|---|
| **Cohere Transcribe 2 Nano** | 914 MB | ~1 GB | 14 + auto | **55 ms** (129× RT) | **1.23 s** (208× RT) | Recommended default; instant & accurate |
| **Cohere Transcribe 2** | 4.3 GB | ~4.5 GB | 14 + auto | **153 ms** (46× RT) | **3.30 s** (78× RT) | Maximum accuracy |

Supported languages: English, French, German, Spanish, Italian, Portuguese, Dutch, Polish, Greek, Arabic, Japanese, Chinese, Korean, Vietnamese, plus automatic language detection. Each model keeps its own license (see its page on Hugging Face). Models are stored in `~/Library/Application Support/Diktation/models` and verified by SHA-256.

## Build from source

You need the Xcode command line tools, Rust (via [rustup](https://rustup.rs)) and CMake.

```sh
git clone https://github.com/Senooy/Diktation.git
cd Diktation
./bundle.sh          # builds the Rust core and the SwiftUI app, then signs Diktation.app
open Diktation.app
```

Starting with 1.2.0, Sparkle checks for updates automatically and supports background downloads. Controls are in Settings → Updates. Older versions require one final manual installation. See the [distribution guide (French)](docs/mises-a-jour.md) for signing, notarization and GitHub Actions setup.

`./release.sh` builds a notarized DMG (it needs a Developer ID certificate and a `notarytool` keychain profile; see the script header). Command-line tools for testing without the UI:

```sh
target/release/diktation --transcribe sample.wav
target/release/diktation --rewrite com.apple.mail "um hi Marc the quote is ready I'll send it tomorrow"
target/release/diktation --command "translate to French" "I'll get back to you on Monday."
```

The app icon is drawn by `scripts/make_icon.swift` (see its header to regenerate `assets/AppIcon.icns`).

## How it works

Diktation is a single process: a SwiftUI app linking a Rust core built as a static library.

```
SwiftUI app (app/Sources)          Rust core (src/, libdiktation.a)
  windows, onboarding, pill  ◀──▶   C API: dk_start / dk_send / dk_state
  model download                    hotkey  CGEventTap, modifier-only shortcuts
                                    audio   CoreAudio via cpal, 16 kHz, adaptive level meter
                                    engine  Cohere Transcribe 2 (MLX FP16 Metal), kept in memory
                                    vad     adaptive silence trimming & meeting chunking
                                    speakers Pyannote 3.0 + TitaNet diarization (sherpa-onnx)
                                    text    fillers, corrections, voice shortcuts
                                    macos   paste via ⌘V, clipboard restore, selection
                                    assist  per-app tone, command mode
                                    store   SQLite history
diktation-llm (llm/main.swift)  ◀── Apple Intelligence (FoundationModels), JSON lines
```

The core runs on its own thread and sends the UI two kinds of events: `changed` (re-read the state snapshot) and `pill` (what the floating pill should show, about 30 times a second while listening).

## Acknowledgements

- [Sparkle](https://sparkle-project.org/) for signed macOS updates.

- [Cohere Transcribe 2](https://huggingface.co/CohereLabs) and [Apple MLX](https://github.com/ml-explore/mlx) (MIT), with `crates/cohere-mlx` derived from [cohere_transcribe_rs](https://github.com/second-state/cohere_transcribe_rs) (Apache-2.0).
- [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) by k2-fsa (Apache-2.0) and [ONNX Runtime](https://github.com/microsoft/onnxruntime) (MIT) for local speaker diarization (Pyannote 3.0 + NVIDIA TitaNet).
- [cpal](https://github.com/RustAudio/cpal), [objc2](https://github.com/madsmtm/objc2), [rusqlite](https://github.com/rusqlite/rusqlite).

## License

[MIT](LICENSE) © 2026 Younes Khelifi

# LenDo

A desktop workspace for MV and PV editors and animators who work with VTubers. Queue, storyboards, slide designs, idea boards, to-dos, clients, calendar and earnings in one app, in English or Thai.

Made by Zuiya Kinjo.

## Install

Download `LenDo-<version>-setup.exe` from [Releases](https://github.com/ZuiyaKinjo/LenDo/releases/latest) and run it. It installs for your Windows user only, so no admin prompt. When a new version is published, LenDo shows an **Update** button in the sidebar that downloads and installs it, then opens LenDo again.

Your data lives in `%APPDATA%\LenDo` (`data.json` plus imported images and audio in `media`). Updates and uninstalling never touch it.

## Pages

| Page | What it does |
| --- | --- |
| Overview | Active work, open tasks, money waiting, and a 5-week production timeline |
| Queue | Commissions on a board by stage. Drag cards between stages. Each project has a sheet with client, dates, price in baht or dollars, progress, a work timer and links to its boards |
| Calendar | Deadlines, tasks and your own events on a month |
| To do | Tasks grouped by due date. Finished ones stay on the page, on top or at the bottom |
| Storyboard | A small edit timeline with shot, text and audio layers, a BPM grid, waveform, playback and shot list export |
| Design | Slide decks: text, shapes, lines, images, present full screen |
| Idea board | An endless canvas for stickies, text, shapes, sections, images and arrows |
| Clients | Contacts, profile pictures, rates and project history |
| Earnings | Paid by month, by client, outstanding, and your effective hourly rate |
| Library | Links and files you reuse: fonts, SFX, model sheets, tutorials |

Ctrl+C / Ctrl+V copies items inside LenDo and pastes images or text from other apps into Storyboard, Design and Idea board.

## Build from source

Needs Rust (stable) on Windows.

```powershell
cargo run --release
```

Installer (needs [NSIS](https://nsis.sourceforge.io)):

```powershell
.\build-installer.ps1
```

## Publish an update

1. Raise `version` in `Cargo.toml`
2. Commit
3. `.\release.ps1 "What changed"`

This builds the installer and creates a GitHub release with it attached. Installed copies find it on their next start, or from Settings → Check for updates.

## Translating

Thai text lives in `src/i18n_th.tsv`, one `English<TAB>Thai` pair per line. Lines that are missing fall back to English.

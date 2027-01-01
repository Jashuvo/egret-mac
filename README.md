![Egret: see what fills your Mac, and get the room back](docs/pictures/banner.png)

# Egret

[![Tests](https://github.com/Jashuvo/egret-mac/actions/workflows/ci.yml/badge.svg)](https://github.com/Jashuvo/egret-mac/actions)
![macOS: 14 or later](https://img.shields.io/badge/macOS-14_or_later-black)
![Rust: Apple controls](https://img.shields.io/badge/Rust-Apple_controls-b7410e)
![Chips: Apple only](https://img.shields.io/badge/Chips-Apple_only-555)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)

[Read this first](#read-this-first) · [Screenshots](#screenshots) · [What it does](#what-it-does) · [What it never touches](#what-it-will-never-touch) · [Build it](#build-it)

Shows what fills your Mac's disk, in plain words, and clears what can go. It knows about a hundred kinds of space: caches, old updates, simulators, emulators, Docker's disk, build folders, and the long memory of AI tools. No account, no statistics, nothing goes online.

| Who it is for | What you get |
|---|---|
| Your disk is full and you don't know why | Every large thing by name, with what it is and whose it is |
| You build software | Simulators, build folders and package caches in one list |
| You use AI tools every day | Their chats by name, with the room each one takes |

## How it works

```mermaid
flowchart LR
  A[Looks at the disk,<br/>changes nothing] --> B[One list, in plain words]
  B --> C{You tick and<br/>press Clean}
  C --> D[Caches that come back<br/>by themselves: cleared]
  C --> E[Anything that might be<br/>your work: to the Trash]
  D --> F[Removed: what went,<br/>and the way back]
  E --> F
```

## Read this first

**Egret deletes files.** It is careful, but it is young:

- **3.1.0, the version here,** passes its tests on macOS 27, on pretend disks, and builds with Apple's tools. It has cleaned a real disk once, on one Mac with an Apple chip and macOS 27.
- **3.0.0** looked at and cleaned a real disk on one Mac with an Apple chip and macOS 27, and cleared about 5 GB there. Its Shrink saved little or nothing.
- **1.0.0 and 2.0.0** ran on the same Mac, and freed about 40 GB there.
- **Shrink** has been used once on real chats: 897 files went from 9.4 to 5.7 GB on that Mac, and all of them could still be read. Each copy is compared letter by letter before it takes the old file's place.
- **Known fault:** with more than one npm on a Mac, Egret can say it uninstalled a command line program that is still there.

Have a backup, such as Time Machine, before you let it clear anything, and look at the list before you press Clean. As the [licence](LICENSE) says, there is no warranty.

## Screenshots

### Free Up Space

![A list of what is safe to clean, with sizes and an explanation for each](docs/pictures/1-free-up-space.png)

### AI Chats

![Conversations with AI tools by name, with their sizes](docs/pictures/2-ai-chats.png)

### Files

![Folders by size beside a round map of the disk](docs/pictures/3-files.png)

### Apps

![Apps with everything they keep, and one picked](docs/pictures/4-apps.png)

### In the dark

![The first page in dark colours](docs/pictures/5-dark.png)

These are Egret's own windows on a Mac. The disk, files, chats and sizes in them are made up, and the names of real apps are only there as examples.

## What it does

- **Free Up Space:** one list of what can go, each with what it is, whose it is, and what happens when it's gone.
- **AI Chats:** conversations with Claude Code, Codex and Antigravity by name, with their size.
- **Files:** what is where, the largest files, and what macOS counts as "Documents".
- **Apps:** each app with all the files it left around, removed together.
- **Removed:** what went, how much room it gave, and a way back for what is in the Trash.

## What it will never touch

Keychains, mail, messages, photo libraries, iCloud, passwords and macOS itself. What might be your own work is never ticked for you and only goes to the Trash. An AI chat with pictures, films or documents made in it never goes along with others. Nothing is done as administrator. The full rules are in [SECURITY.md](SECURITY.md).

## Build it

You need a Mac with an Apple chip and macOS 14 or later, Apple's Command Line Tools (`xcode-select --install`) and [Rust](https://rustup.rs). For the current look of macOS, use the tools for macOS 26 or later.

```sh
scripts/build-app.sh
```

Then drag `build/Egret.app` into **Applications**, open it, and give it **Full Disk Access** when it asks, so it can see hidden folders. macOS forgets that after every new build unless you sign with a certificate of your own: see [docs/SIGNING.md](docs/SIGNING.md).

To only look, without a window and without changing anything:

```sh
build/Egret.app/Contents/MacOS/Egret --look
```

The tests make whole pretend disks and need 15 GB free for a moment: `scripts/test.sh`

## Take it off again

Quit Egret, move the app to the Trash, and delete `~/Library/Application Support/Egret` and `~/Library/Logs/Egret.log`.

## More

- [docs/HOW-IT-WORKS.md](docs/HOW-IT-WORKS.md): how the code is laid out, and how it is tested
- [CONTRIBUTING.md](CONTRIBUTING.md), [CHANGELOG.md](CHANGELOG.md)
- Licence: [MIT](LICENSE). The libraries it uses: [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)

Written with Claude, Anthropic's AI assistant.

Egret is not made or endorsed by Apple or by any maker of the apps it knows.

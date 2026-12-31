# Egret

<img src="docs/icon.png" width="96" alt="Egret's icon">

Shows what fills your Mac's disk, in plain words, and clears what can go. It knows about a hundred kinds of space: caches, old updates, simulators, emulators, Docker's disk, build folders, and the long memory of AI tools.

Written in Rust on Apple's own controls. No account, no statistics, nothing goes online.

![A drawn preview of the first page](docs/preview.png)

*This is a drawing of the first page with made-up data, made without a Mac. The real app uses Apple's font, icons and glass.*

## Read this first

**Egret deletes files.** It is careful, but it is young:

- **3.0.0, the version here,** passes its tests on macOS 27, on pretend disks, and builds with Apple's tools. Nobody has opened it on a real Mac yet.
- **1.0.0 and 2.0.0** ran on one Mac with an Apple chip and macOS 27, and freed about 40 GB there.
- **Shrink** (keeping AI chats in less room) has never been used on real chats. Only the macOS command behind it was tried, on one made-up file.

Have a backup, such as Time Machine, before you let it clear anything, and look at the list before you press Clean. As the [licence](LICENSE) says, there is no warranty.

## What it does

- **Free Up Space:** one list of what can go, each with what it is, whose it is, and what happens when it's gone.
- **AI Chats:** conversations with Claude Code, Codex and Antigravity by name, with their size.
- **Files:** what is where, the largest files, and what macOS counts as "Documents".
- **Apps:** each app with all the files it left around, removed together.
- **Removed:** what went, how much room it gave, and a way back for what is in the Trash.

## What it will never touch

Keychains, mail, messages, photo libraries, iCloud, passwords and macOS itself. What might be your own work is never ticked for you and only goes to the Trash. Nothing is done as administrator. The full rules are in [SECURITY.md](SECURITY.md).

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

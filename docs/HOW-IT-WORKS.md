# How Egret is made

- `core/` decides everything. It runs and is tested on any system.
- `app/` is the window and the calls into macOS, through the [objc2](https://github.com/madsmtm/objc2) crates.
- `tools/shot` draws every page without a Mac.

## The core

- `scan.rs`, `bulk.rs`, `disk.rs` read a disk, with real sizes: sparse files, copies that share blocks, files with several names, files that are only in the cloud. A file in the cloud is never opened.
- `rules.rs` knows about 100 places and what each is. `find.rs` knows the rest (Docker, emulators, simulators, projects, apps that are gone, old versions, snapshots, big files) and makes the list. `known.rs` has names for large places no rule speaks of.
- `apps.rs` says whose a folder is, and whether that app is still there. `roster.rs` lists each app with all its files.
- `guard.rs` is the last look before anything goes. `remove.rs` erases, never through a link nor on to another disk. `clean.rs` does what was chosen, with the Trash, undo and history.
- `talks.rs` lists conversations with AI tools by name. `squeeze.rs` keeps their text in less room with macOS's own file compression, compared letter by letter before it takes the file's place.
- `facts.rs` holds all that one look learned, `live.rs` keeps it true after each step, and `keep.rs` writes it down, so the app opens with the last look. Raise `SHAPE` in `keep.rs` whenever a type it writes changes.
- `desk.rs` holds the pages as lines for a table, and `press(Act) -> Want` says what the Mac side has to do. `draw.rs` and `scene.rs` are the drawn parts, as shapes and words.

## The Mac side

`window.rs` has the split view, tables and toolbar, `kit.rs` the small parts, `canvas.rs` draws a scene and speaks it to VoiceOver. `app.rs` does what `Want` says, in the background. `hands.rs` moves, erases and swaps files. `look.rs` asks macOS's own tools.

## Tests

```sh
scripts/test.sh          # fixed tests
scripts/test.sh chance   # and disks made by chance, with every button pressed
```

- `tests/mac.rs` is a developer's Mac, `tests/tricks.rs` has disks made to mislead it, `tests/talks.rs` seven ways for shrinking to go wrong, `tests/live.rs` compares the kept picture with a new look.
- `tests/chance.rs` makes disks out of names that mean something, with a person's own files strewn in between, and presses everything. Nothing of the person's may be gone, and what went to the Trash has to come back as it was.

The made-up disks take real room, up to 15 GB for a moment, so `test.sh` checks for that first. `EGRET_ROUNDS`, `EGRET_SEED` and `EGRET_AT_ONCE` choose how many random disks, which ones, and how many at a time. So far the tests have only run on Linux. They compile for the Mac as well, where `bulk.rs` reads folders in a faster way.

## Looking at the pages without a Mac

```sh
INTER=/folder/with/Inter/otf cargo run --release --manifest-path tools/shot/Cargo.toml -- /tmp/shots
```

The pages are drawn with the font [Inter](https://rsms.me/inter/) in place of Apple's, letters in place of icons, and made-up data. Look at them after each change to a page.

## On the Mac

- Log: `~/Library/Logs/Egret.log`, with the whole report after each look.
- Data: `~/Library/Application Support/Egret`.

## Icons

The drawing is `art/icon.svg`. To make the picture file again:

```sh
cargo build --release --manifest-path tools/iconr/Cargo.toml
mkdir -p build/icon
tools/iconr/target/release/iconr art/icon.svg build/icon 16 32 64 128 256 512 1024
python3 tools/icns.py packaging/AppIcon.icns build/icon
```

After changing a library, run `python3 tools/notices.py` to write the list of licences again.

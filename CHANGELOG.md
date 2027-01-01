# Changes

## 3.1.1
- What was cleaned stays gone. An app update from the last three days is left alone, since it may still wait to be installed, and of Homebrew's cache only the installers go: its lists were made again at once.
- A command line program installed with npm is uninstalled from the place it lies in, also with more than one npm on the Mac. If it is still there afterwards, Egret says so.

## 3.1.0
- Shrinking conversations works. Before, it relied on macOS's `ditto`, which saves nothing on macOS 27 and gives up on most long conversations. Egret now does the squeezing itself, in macOS's own format.
- A conversation with pictures, films, documents or other files made in it is never removed along with others, and is left out of "Old conversations". Picked by itself, it still goes to the Trash.

## 3.0.0
- Rebuilt around ordinary lists: pick many things, press Delete, and ⌘Z brings back what went to the Trash. No question for each one, and no new look at the disk after every step.
- A page for conversations with AI tools, by name: remove old ones, or keep their text in less room.
- Opens with the results of the last look.

## 2.0.0
- A new window with a map of the disk, and apps with all their files.

## 1.0.0
- First version: says in plain words what fills the disk, and clears what can go.

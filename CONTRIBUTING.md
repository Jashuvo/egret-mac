# Helping with Egret

Bug reports and small fixes are welcome. For something larger, please open an issue first, so nobody builds what then doesn't fit.

## Reporting a bug

Say which macOS version and which kind of Mac, what you did, and what happened. **Help > Show Report** has all that Egret found, without names of your files. The log has more, names of folders included. Read either before you post it.

## Changing the code

- Rules and decisions belong in `core/`, where they can be tested on any computer. `app/` only carries them out on a Mac.
- Run `scripts/test.sh` before you send a change, and `scripts/test.sh chance` when you touched anything that removes files. A new rule about a place needs a test for what must **stay**.
- Say in the pull request whether you ran the app on a real Mac, and on which macOS.
- Keep words on the screen short and plain.
- Never add a key, a certificate, a recording or anything from your own Mac.

By sending a change you agree that it is published under this project's licence (see `LICENSE`).

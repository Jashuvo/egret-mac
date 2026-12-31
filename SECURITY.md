# Security

If you find a way Egret could harm somebody, please don't open a public issue. Use **Security > Report a vulnerability** on this project's GitHub page, which only the maintainer can read.

Egret removes files, so anything that makes it take the wrong one counts as a security problem. The rules it keeps:

- Ticked by itself is only what comes back by itself or was thrown away already, and that no open app uses.
- What may hold somebody's work is never ticked and only goes to the Trash.
- Nothing is done as administrator. Docker volumes are never removed.
- Keychains, mail, messages, photo libraries, iCloud, passwords and macOS itself are never touched (`core/src/guard.rs`).
- It goes online for nothing.

# AgentCastle

A desktop workspace for developers who run several AI coding sessions at once.

AgentCastle keeps your projects in one window: each session runs in its own tab, and the app tells you when a session has finished or is waiting for your approval, so you do not have to keep switching between terminals.

> **Status:** v0.1.0 is released. Early version, feedback is welcome.

## Install

Get AgentCastle from the [Microsoft Store](https://apps.microsoft.com/detail/9PP9GXFBCDKW).

## Features

- Embedded terminal tabs for Claude Code, with per-project working folders
- Approve / Deny permission requests from the app via Claude Code hooks (owner-only named pipe)
- Hooks page: see what each hook does and switch it on or off
- Project list read from your notes; English and Turkish interface

## Requirements

- Windows 11
- The Claude Code CLI, installed and signed in. AgentCastle runs the official CLI and uses its own sign-in; it never asks for your Claude credentials.

## Project list (optional)

AgentCastle can list your projects in the sidebar. Without a project list you can still open sessions with "No project".

In Settings, set **Vault folder** to a notes folder that contains a `memory.md` file, and **Root folder** to the folder your code folders are in. In `memory.md`, add a section named `## Projects` with a table:

```markdown
## Projects

| Project | State | Code | Card |
|---|---|---|---|
| **weather-app** | Forecast app · active · last session 2026-12-08 | `weather-app` | `weather-app/status.md` |
| **blog** | Static blog · on hold | `sites\blog` | [[blog/memory]] |
| **api-server** | REST API · closed | none | |
```

- **Project:** the name in `**bold**`; text after it in parentheses is shown as an alias.
- **State:** a summary, then `active`, `on hold` or `closed`, and optionally `last session YYYY-MM-DD`, separated by ` · `. Active projects come first, newest session first; closed projects are hidden from the session picker.
- **Code:** the code folder, relative to the Root folder (`none` or `-` if there is none). With **Session folder → Project's code folder**, sessions start there.
- **Card:** optional status card, relative to the Vault folder, as `path.md` or an Obsidian link `[[path]]`. When a session starts, Claude gets the card's contents as context.

Turkish headings and words also work: `## Proje tablosu`, `aktif`, `beklemede`, `kapalı`, `son oturum`, `yok`.

## License

GNU General Public License v3.0 only (GPL-3.0-only). See [LICENSE](LICENSE) and [NOTICE](NOTICE).

You may use, study, modify and share AgentCastle. If you distribute a modified version, you must release its source code under the same license.

AgentCastle is an independent project and is not affiliated with or endorsed by Anthropic.

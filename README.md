# AgentCastle

A desktop workspace for developers who run several AI coding sessions at once.

AgentCastle keeps your projects in one window: each session runs in its own tab, and the app tells you when a session has finished or is waiting for your approval, so you do not have to keep switching between terminals.

> **Status:** v0.1.2 is released. Early version, feedback is welcome.

## Install

Get AgentCastle from the [Microsoft Store](https://apps.microsoft.com/detail/9PP9GXFBCDKW).

## Features

- Embedded terminal tabs for Claude Code, with per-project working folders
- Approve / Deny permission requests from the app via Claude Code hooks (owner-only named pipe)
- Hooks page: see what each hook does and switch it on or off
- Sessions run only AgentCastle's hooks and the ones you add; hooks and plugins from your Claude Code settings or from the repository are not loaded
- Projects with their own notes, kept in the AgentCastle home folder; agents and skills you add or let Claude draft
- English and Turkish interface

## Requirements

- Windows 11
- The Claude Code CLI, installed and signed in. AgentCastle runs the official CLI and uses its own sign-in; it never asks for your Claude credentials.

## Home folder

AgentCastle keeps everything it manages in `%USERPROFILE%\AgentCastle`, created on first start:

| Folder | Contents |
|---|---|
| `Vault` | Notes: map, rules, the project table and one status card per project |
| `Hooklar` | Hooks you added |
| `Ajanlar`, `Skiller` | Agents and skills you added |
| `Projeler` | Code folders of new projects (you can choose another folder in Settings) |
| `Arşiv` | Removed agents and skills |

A project's status follows your work: it is **active** if you sent Claude a message for it in the last 30 days and **on hold** otherwise. To close it, tell Claude in a session that the project is finished ("project Alfa is done"); to open it again, ask Claude to reopen it.

Create a project with **+ New project**. A project with a code folder opens its session in that folder; others open in the home folder. The project table in `Vault/memory.md` is built from the cards. Importing existing notes or linking existing code folders is not supported yet.

## License

GNU General Public License v3.0 only (GPL-3.0-only). See [LICENSE](LICENSE) and [NOTICE](NOTICE).

You may use, study, modify and share AgentCastle. If you distribute a modified version, you must release its source code under the same license.

AgentCastle is an independent project and is not affiliated with or endorsed by Anthropic.

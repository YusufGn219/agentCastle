# AgentCastle Privacy Policy

*Last updated: 2026-12-08*

AgentCastle is a desktop app for Windows that runs the Claude Code command-line tool (CLI) in tabs. This policy explains what data AgentCastle handles.

## Summary

- AgentCastle does not collect, send or sell any personal data.
- AgentCastle has no account, no analytics, no telemetry and no advertising.
- AgentCastle itself makes no network connections. Everything it stores stays on your computer.

## What AgentCastle stores on your computer

AgentCastle keeps these files in `%APPDATA%\agentcastle\` on your own computer:

- `settings.json`: your settings (folder paths, language, notification, terminal and hook choices).
- `hooks.json`: the hook configuration AgentCastle passes to the Claude Code CLI when it starts a session.
- `sessions.jsonl`: a local list of session starts (session id, project name, tab, how the session started, time). It is used only to show and resume your own sessions.

AgentCastle reads files you point it to, such as the project list (`memory.md`) in the notes folder you choose in Settings, and a project's status card. These files are only read on your computer.

You can delete these files at any time. Uninstalling AgentCastle removes the app; you can delete the `%APPDATA%\agentcastle\` folder to remove its settings too.

## Claude Code and Anthropic

AgentCastle starts the official Claude Code CLI that you installed and signed in to yourself. AgentCastle never asks for, reads or stores your Claude credentials.

What you type into a Claude Code session, and the files Claude Code reads, are sent by the Claude Code CLI to Anthropic under your own agreement with Anthropic. AgentCastle is not part of that connection. See Anthropic's privacy policy: https://www.anthropic.com/legal/privacy

AgentCastle is an independent project. It is not affiliated with, endorsed by or sponsored by Anthropic.

## Notifications

AgentCastle shows Windows notifications on your computer (for example "waiting for approval"). Notification text is created locally. You can hide notification details in Settings.

## Children

AgentCastle is a developer tool and is not directed at children.

## Changes

If this policy changes, the new version will be published at this address with a new date.

## Contact

Questions or problems: open an issue at https://github.com/YusufGn219/agentCastle/issues

---

# AgentCastle Gizlilik Politikası (Türkçe)

*Son güncelleme: 2026-12-08*

AgentCastle, Claude Code komut satırı aracını (CLI) sekmelerde çalıştıran bir Windows masaüstü uygulamasıdır.

- AgentCastle hiçbir kişisel veriyi toplamaz, göndermez ya da satmaz.
- Hesap, analiz, telemetri ve reklam yoktur.
- AgentCastle kendisi hiçbir ağ bağlantısı kurmaz; sakladığı her şey bilgisayarınızda kalır.

**Bilgisayarınızda saklananlar** (`%APPDATA%\agentcastle\`): `settings.json` (ayarlarınız), `hooks.json` (Claude Code'a verilen hook ayarı), `sessions.jsonl` (oturum başlangıçlarının yerel listesi). Ayarlarda seçtiğiniz not klasöründeki proje listesi ve durum kartları yalnız bilgisayarınızda okunur. Bu dosyaları istediğiniz zaman silebilirsiniz.

**Claude Code ve Anthropic:** AgentCastle, sizin kurup giriş yaptığınız resmî Claude Code CLI'ı başlatır; Claude kimlik bilgilerinizi istemez, okumaz, saklamaz. Oturuma yazdıklarınızı ve Claude Code'un okuduğu dosyaları Claude Code CLI, Anthropic ile kendi sözleşmeniz kapsamında Anthropic'e gönderir; AgentCastle bu bağlantının parçası değildir. AgentCastle bağımsız bir projedir; Anthropic ile bağlantısı yoktur.

**İletişim:** https://github.com/YusufGn219/agentCastle/issues

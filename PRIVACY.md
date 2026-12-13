# AgentCastle Privacy Policy

*Last updated: 2026-12-13*

AgentCastle is a desktop app for Windows that runs the Claude Code command-line tool (CLI) in tabs. This policy explains what data AgentCastle handles.

## Summary

- AgentCastle does not collect, send or sell any personal data.
- AgentCastle has no account, no analytics, no telemetry and no advertising.
- AgentCastle itself makes no network connections. Everything it stores stays on your computer.

## What AgentCastle stores on your computer

AgentCastle keeps its files in two folders on your own computer.

In `%USERPROFILE%\AgentCastle\` (the home folder): your notes and project cards, the hooks, agents and skills you add, items you removed, and the code folders of new projects unless you choose another place.

In `%APPDATA%\agentcastle\`:

- `history\`: your session history, shown on the History page. It contains the **full text** of the messages you send and of Claude's replies, the commands that were run, the files that were changed, and the approvals and hook blocks. It is not deleted automatically.
- `chats.jsonl` and `sessions.jsonl`: a list of your conversations and session starts (session id, project name, chat number, time), used to show and resume your own sessions.
- `settings.json`, `hooks.json`, `session-memory.md`, `plugin\`: your settings and what AgentCastle passes to the Claude Code CLI when it starts a session.
- `session-settings\`: a copy of your Claude Code settings without hooks and plugins, one per open tab. It can include environment variables you defined there. It is removed the next time AgentCastle starts.

AgentCastle also reads your Claude Code settings files, the permission rules of the project you open, and checks which of your conversations Claude Code still keeps so it can offer to resume them. It changes your Claude Code settings file only when you switch one of your own hooks off or on at the Hooks page; before each change it saves a copy of that file in `%APPDATA%\agentcastle\claude-settings-backups\`, and these copies are kept until you delete them.

You can delete these files at any time. Uninstalling AgentCastle removes the app; delete the two folders above to remove your notes, history and settings too.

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

*Son güncelleme: 2026-12-13*

AgentCastle, Claude Code komut satırı aracını (CLI) sekmelerde çalıştıran bir Windows masaüstü uygulamasıdır.

- AgentCastle hiçbir kişisel veriyi toplamaz, göndermez ya da satmaz.
- Hesap, analiz, telemetri ve reklam yoktur.
- AgentCastle kendisi hiçbir ağ bağlantısı kurmaz; sakladığı her şey bilgisayarınızda kalır.

**Bilgisayarınızda saklananlar:**

- `%USERPROFILE%\AgentCastle\`: notlarınız ve proje kartları, eklediğiniz hook, ajan ve skill'ler, kaldırdıklarınız, yeni projelerin kod klasörleri (başka yer seçmediyseniz).
- `%APPDATA%\agentcastle\history\`: Geçmiş sayfasında gördüğünüz oturum geçmişi. Gönderdiğiniz mesajların ve Claude'un cevaplarının **tam metni**, çalıştırılan komutlar, değiştirilen dosyalar, onaylar ve hook engelleri. Kendiliğinden silinmez.
- `%APPDATA%\agentcastle\` içindeki diğer dosyalar: sohbet ve oturum listesi, ayarlarınız, Claude Code'a verilen ayarlar. `session-settings\` içinde, açık her sekme için Claude Code ayarlarınızın hook ve eklenti dışındaki kopyası durur (orada tanımladığınız ortam değişkenleri dahil); uygulama bir sonraki açılışta siler.

AgentCastle ayrıca Claude Code ayar dosyalarınızı, açtığınız projenin izin kurallarını ve hangi konuşmaların hâlâ durduğunu yalnız bilgisayarınızda okur. Claude Code ayar dosyanızı yalnız Hook'lar sayfasında kendi hook'larınızdan birini kapatıp açtığınızda değiştirir; her değişiklikten önce dosyanın kopyasını `%APPDATA%\agentcastle\claude-settings-backups\` klasörüne alır, bu kopyalar siz silene kadar durur. Bu dosyaları istediğiniz zaman silebilirsiniz; uygulamayı kaldırmak iki klasörü silmez.

**Claude Code ve Anthropic:** AgentCastle, sizin kurup giriş yaptığınız resmî Claude Code CLI'ı başlatır; Claude kimlik bilgilerinizi istemez, okumaz, saklamaz. Oturuma yazdıklarınızı ve Claude Code'un okuduğu dosyaları Claude Code CLI, Anthropic ile kendi sözleşmeniz kapsamında Anthropic'e gönderir; AgentCastle bu bağlantının parçası değildir. AgentCastle bağımsız bir projedir; Anthropic ile bağlantısı yoktur.

**İletişim:** https://github.com/YusufGn219/agentCastle/issues

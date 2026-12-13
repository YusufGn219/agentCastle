# Microsoft Store submission notes (v0.1.0)

*Draft, 2026-12-08. Partner Center product: AgentCastle, Store ID 9PP9GXFBCDKW, package family `AlamutLabs.AgentCastle_hkt2akbbrerpc`.*

## Decisions already made
- Price: free. No in-app purchases, no ads.
- Visibility: hidden for the first release (reachable only by direct link), made public later.
- Listings: English (United States) and Turkish (Turkey) — see `listing-en.md`, `listing-tr.md`.
- Privacy policy: `PRIVACY.md` on the public GitHub repository (reachable after the first push to `prod`).
- Submission is sent for certification only after the release commit and the `v0.1.0` tag on `prod` are pushed (the privacy policy URL must work). The package itself may be uploaded earlier (see the checklist).

## Pricing and availability
- Markets: all markets.
- Visibility: "Private audience" is not needed; choose "Make this product available but not discoverable in the Store" (direct link only).
- Schedule: leave the base schedule as it is. Manual release is set in "Submission options" (see below).
- Pricing: Free (Default market group, currency USD, retail price 0). Free trial: none. (Saved 2026-12-09: section shows Complete.)

## Packages
- Device family availability: **Windows 10/11 Desktop** only. Leave Mobile, Xbox, Team and Mixed Reality unchecked. Uncheck "Let Microsoft decide whether to offer the app to future device families".
- The package declares two languages (`en-us`, `tr-tr` in `AppxManifest.xml`); they appear under "Languages supported in packages" after the upload. Do not add them again under additional listing languages. The Store listing pages are filled in after the upload.
- Section shows "Missing" until the `.msix` is uploaded.

## Submission options
- Publishing hold: "Do not publish this submission until I select Publish now" (manual release). Leave the notification audience as it is.
- Certification notes are not on this page: they go to "Additional Testing Information" (see "Notes for certification" below).
- The `runFullTrust` justification field appears after the package is uploaded.

## Properties
- Category: Developer tools. Subcategory: **Utilities** (the list has no "None": Database, Design tools, Development kits, Device Portal Providers, Networking, Reference + training, Servers, Utilities, Web hosting). No secondary category.
- "Does this product access, collect, or transmit personal information?": **No** (answering Yes would require a privacy policy URL that is not reachable before the first push to `prod`).
- Support info: Website https://github.com/YusufGn219/agentCastle; Support contact info https://github.com/YusufGn219/agentCastle/issues. Leave phone number and address empty (they would be public).
- Privacy policy URL (Store listing): https://github.com/YusufGn219/agentCastle/blob/prod/PRIVACY.md
- Display mode (Mixed Reality): leave everything unchecked.
- Product declarations:
  - "This app has been tested to meet accessibility guidelines": leave unchecked (not formally tested).
  - "Customers can install this app to alternate drives or removable storage": allow.
  - "Windows can include this app's data in automatic backups to OneDrive": allow.
  - "Customers can use Windows 10/11 features to record and broadcast clips": **uncheck** (it is checked by default; only supported for the Games category).
  - "Incorporates generative AI features": leave unchecked (AgentCastle has no AI features of its own; it runs the user's own Claude Code CLI).
  - Purchases outside the Store, pen and ink: unchecked.
- System requirements table: no hardware boxes; Memory, recommended column: 8 GB, minimum column: not specified. The minimum Windows version (10 version 2004, build 19041) comes from `AppxManifest.xml`, not from this page.
- Additional requirement text: "Requires the Claude Code CLI, installed and signed in." Not on the Properties page; enter it in the Store listing's system requirements field (see `listing-en.md`).

## Age ratings (IARC questionnaire)
Questionnaire as shown in Partner Center (2026-12-09). Start: "I'm ready to complete the IARC questionnaire". App Type: **All Other App Types** (not Game, not Social or Communication). "Ratings obtained directly from a ratings board / physical media": **No**.
- Downloaded App (ratings-relevant content in the package): **No**.
- User Content Sharing (users interact or exchange content with each other): **No**. (The app talks only to the user's own Claude Code CLI; there is no chat between users.)
- Online Content (content not in the package but reachable from the app, including generated AI content): **Yes**. The questionnaire names generated AI content explicitly, and the tab shows what the user's Claude Code CLI generates. A 12+ style rating is possible; accept what the questionnaire gives.
- Promotion or sale of age-restricted products or activities: **No**.
- Miscellaneous: shares the user's precise location **No**; purchase of digital goods **No**; cash rewards, gift cards, crypto or NFTs **No**; web browser or search engine **No**; primarily a news or educational product **No**.

Note: Claude Code is an AI tool that can generate any text the user asks for; AgentCastle does not generate content itself. IARC shares the publisher display name and email address with the rating bodies for correspondence.

## Restricted capability justification: `runFullTrust`
Paste into "Why do you need the runFullTrust capability?":

> AgentCastle is a desktop terminal workspace. It starts the user's own Claude Code command-line tool (claude.exe) in a pseudo-console (Windows ConPTY), reads and writes that console, and runs a small helper program (agentcastle-hook.exe, shipped in the package) that Claude Code calls for status events. It talks to the helper over a local named pipe. Starting and controlling external console processes, using ConPTY and named pipes require a full-trust desktop process; the app is a Win32 (Tauri/WebView2) application packaged as MSIX. The app makes no network connections of its own.

## Notes for certification
Paste into "Additional Testing Information" (left menu, Supplemental info); only the certification testers see it:

> AgentCastle is a tab-based workspace for the Claude Code CLI (a third-party developer tool by Anthropic). To use its main features the tester needs the Claude Code CLI installed (https://docs.claude.com/en/docs/claude-code) and signed in with a Claude account.
>
> Without Claude Code, the app still starts and shows its Settings page (the "Claude Code CLI" field reports that the tool is not working), the Hooks page and the empty workspace.
>
> With Claude Code: click "+ Open session", then "No project" (a notes folder with a project list is optional). A tab opens and Claude Code starts inside it. Type a message; the tab status changes to "running" and then "your turn", and a Windows notification appears if the window is not in front. When Claude asks for permission to run a command, "Approve" / "Deny" buttons appear in the tab and in the notification.
>
> The app makes no network connections itself and collects no data. Source code: https://github.com/YusufGn219/agentCastle
>
> The optional WACK "Blocked executables" check flags process-launch APIs and cmd references: the app's purpose is to start the user's Claude Code CLI in a pseudo-console; it does not launch cmd or bash on its own.

## Screenshots
Required: at least 1 desktop screenshot, 1366×768 or larger (PNG). Plan: 4 screenshots at 1920×1080, each in English and Turkish.
1. Workspace with three tabs in different states (running, needs approval, your turn) and the waiting list.
2. Approval bar in a tab with Approve / Deny.
3. Hooks page.
4. Settings page.

Rules for the screenshots:
- Use a demo notes folder with made-up projects (for example "weather-app", "blog", "api-server"); no real project names, paths or user names.
- Use a demo Windows user path or crop paths out; the Settings page shows full paths.
- Do not show Anthropic logos or the Claude Code start banner prominently; the banner contains Anthropic's mark. Prefer frames where the banner has scrolled away.
- No personal notifications or other apps on screen.

Made on 2026-12-08: `screenshots/en-1-workspace.png` … `en-4-settings.png` and `tr-1` … `tr-4` (1920×1080, demo notes and projects on a mapped `S:` drive, Claude Code started with project settings only so no personal configuration shows). Known details: the Settings shots show the demo launcher path `S:\bin\claude-demo.cmd`; `en-2-approval.png` shows the small Claude Code start banner at the top.

Store logos come from the package (`Assets\StoreLogo.png`). Optional: a 1:1 Store display image (300×300) and a 2:3 poster (720×1080), not required for a hidden release.

## Pre-submission checklist
- [ ] `prod` has the release commit and tag `v0.1.0`; the public repository shows `PRIVACY.md` at the URL above.
- [x] `tauri.conf.json` version and `AppxManifest.xml` version are 0.1.0(.0).
- [x] Release build: `npx tauri build`, then `packaging\msix\build-msix.ps1` → `AgentCastle_0.1.0.0_x64.msix` (2026-12-08, from `dev`). 2026-12-09: user decided to upload the package built from `preprod` (tag `v0.1.0-rc.1`) to Partner Center; the content equals the later `prod` squash.
- [x] WACK passes on the package (2026-12-08: overall PASS; only the optional "Blocked executables" check fails, explained in the certification notes).
- [x] The package is installed and a real Claude Code session is tried inside the packaged app (2026-12-08: session, reply and hook events worked).
- [x] Screenshots made per the rules above.
- [ ] Upload the `.msix` (Partner Center signs it; no own certificate is needed).

## Update 0.1.1 (2026-12-10)
Reason: in the Store build of 0.1.0 the hook helper could not be started (Windows denied access to `agentcastle-hook.exe` inside `WindowsApps`), so approve/deny, notifications and tab status did not work. 0.1.1 copies the packaged helper into `%APPDATA%\agentcastle` and runs it from there; the hook pipe server also retries when creating the next pipe instance fails.
- Package: `src-tauri\target\msix\AgentCastle_0.1.1.0_x64.msix`, built from `preprod` at `3da46f6` (tag `v0.1.1-rc.1`), SHA-256 `885955AFD122BA778251913C3DC3CFF1194D505494C2AAE2778A62B0DC2E9CC0`. The 0.1.0 package that went to the Store is kept beside it as `AgentCastle_0.1.0.0_x64.store-upload.msix`.
- Partner Center: product page → "Start update" → Packages: upload the new `.msix`, keep the listings and other sections, then submit. Manual release ("Publish now") stays as in the first submission.
- "What's new in this version" (English): "Fixes the Microsoft Store build: hooks (approve/deny, notifications, tab status) now work when the app is installed from the Store. The hook server also recovers after a pipe error."
- "Bu sürümdeki yenilikler" (Türkçe): "Microsoft Store sürümünde hook'lar (onayla/reddet, bildirimler, sekme durumu) çalışmıyordu; düzeltildi. Hook sunucusu boru hatasından sonra kendini toparlıyor."
- Not verified before submitting: the fix was covered by unit tests only. A sideloaded install runs from a normal folder, not from `WindowsApps`, so it cannot reproduce the original failure. Verify after the Store install: open a session, trigger a permission request, press Approve.
- `prod` and the public repository stay at 0.1.0 until the Store accepts 0.1.1; then `scripts\release.ps1 -Version v0.1.1` and the usual push.

## Update 0.1.2 (2026-12-13)
Reason: new features since 0.1.1 (history page, app-owned projects, own hooks, agents and skills) and stricter hooks: sessions run only AgentCastle's hooks and the ones the user adds, and the protection covers short folder names.
- Order: the privacy text changed in this version, so `prod` is released and pushed to the public repository before the package is submitted.
- Package: `packaging\msix\build-msix.ps1` from `preprod` → `src-tauri\target\msix\AgentCastle_0.1.2.0_x64.msix`.
- Partner Center: product page → "Start update" → Packages: upload the new `.msix`; Store listings: paste the changed fields from `listing-en.md` and `listing-tr.md` (description, what's new, product features) and replace the screenshots; then submit.
- "What's new in this version": see the listing files.
- Certification notes: replace the sentence in brackets "(a notes folder with a project list is optional)" with "(projects are optional; \"+ New project\" creates one)". The package now ships two helper programs, `agentcastle-hook.exe` and `agentcastle-extra.exe`; name both in the `runFullTrust` justification.
- Visibility: after certification and a check of the installed app, Pricing and availability → Visibility → "Make this product available and discoverable in the Store".
- Checked before submitting (2026-12-13): 155 unit tests; a sideloaded 0.1.2 package registers. Not verified: the Store-signed install, the new hooks inside the packaged app, "Approve" from the notification.

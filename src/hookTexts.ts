import { language } from "./strings";


export type HookGroup =
  | "session"
  | "message"
  | "tools"
  | "permission"
  | "notification"
  | "agents"
  | "compact"
  | "model"
  | "files"
  | "mcp"
  | "locked";

interface Text {
  label: string;
  what: string;
  off: string;
}

interface Entry {
  group: HookGroup;
  tr: Text;
  en: Text;
}

const noLoss = { tr: "Yalnız olay listesine yazılır; kapatınca bir şey kaybolmaz.", en: "Only written to the event list; nothing is lost when off." };

function info(group: HookGroup, trLabel: string, enLabel: string, trWhat: string, enWhat: string): Entry {
  return {
    group,
    tr: { label: trLabel, what: trWhat, off: noLoss.tr },
    en: { label: enLabel, what: enWhat, off: noLoss.en },
  };
}

const texts: Record<string, Entry> = {
  SessionStart: {
    group: "session",
    tr: {
      label: "Oturum başladı",
      what: "Claude'a projenin durum kartını ve kod klasörünü verir; sekmeyi \"boşta\" yapar.",
      off: "Claude proje bağlamı olmadan başlar.",
    },
    en: {
      label: "Session started",
      what: "Gives Claude the project's status card and code folder; marks the tab idle.",
      off: "Claude starts without project context.",
    },
  },
  SessionEnd: {
    group: "session",
    tr: { label: "Oturum bitti", what: "Sekmeyi \"boşta\" yapar.", off: "Sekme son durumunda kalır." },
    en: { label: "Session ended", what: "Marks the tab idle.", off: "The tab keeps its last status." },
  },
  InstructionsLoaded: info("session", "Talimatlar yüklendi", "Instructions loaded", "CLAUDE.md ya da kural dosyası yüklendiğinde.", "When CLAUDE.md or a rules file is loaded."),
  ConfigChange: info("session", "Ayar dosyası değişti", "Settings changed", "Bir ayar ya da skill dosyası değiştiğinde.", "When a settings or skill file changes."),
  UserPromptSubmit: {
    group: "message",
    tr: { label: "Mesaj gönderildi", what: "Sekmeyi \"çalışıyor\" yapar.", off: "Çalışıyor işareti ilk araç kullanımına kadar gecikir." },
    en: { label: "Prompt sent", what: "Marks the tab running.", off: "The running mark waits for the first tool call." },
  },
  UserPromptExpansion: info("message", "Komut açıldı", "Command expanded", "Bir slash komutu metne açıldığında.", "When a slash command expands into a prompt."),
  Stop: {
    group: "message",
    tr: {
      label: "Yanıt bitti",
      what: "\"Sıra sizde\" işareti ve bildirimi.",
      off: "Yanıt bitince sekme \"çalışıyor\"da kalır; \"sıra sizde\" işareti ve bildirimi Claude'un bekleme bildirimiyle yaklaşık bir dakika sonra gelir (\"Claude bildirimi\" de kapalıysa hiç gelmez).",
    },
    en: {
      label: "Reply finished",
      what: "The \"your turn\" mark and notification.",
      off: "The tab stays \"running\" after a reply; the your-turn mark and notification come about a minute later with Claude's idle notification (never, if \"Claude notification\" is off too).",
    },
  },
  StopFailure: {
    group: "message",
    tr: {
      label: "API hatası",
      what: "Kota, kimlik ya da sunucu hatasında sekmeyi kırmızı \"hata\" yapar ve bildirim gönderir.",
      off: "API hataları yalnız terminalde görünür.",
    },
    en: {
      label: "API error",
      what: "On a quota, auth or server error, marks the tab red (error) and notifies you.",
      off: "API errors show only in the terminal.",
    },
  },
  PreToolUse: {
    group: "tools",
    tr: { label: "Araç kullanacak", what: "Çalışıyor işaretini canlı tutar, olay listesine aracı yazar.", off: "Olay listesinde araçlar görünmez." },
    en: { label: "Tool about to run", what: "Keeps the running mark alive; lists the tool in events.", off: "Tools are missing from the event list." },
  },
  PostToolUse: {
    group: "tools",
    tr: { label: "Araç bitti", what: "Onaydan sonra sekmeyi yeniden \"çalışıyor\" yapar.", off: "Onaydan sonra çalışıyor işareti gecikebilir." },
    en: { label: "Tool finished", what: "Marks the tab running again after an approval.", off: "The running mark may lag after an approval." },
  },
  PostToolUseFailure: info("tools", "Araç hata verdi", "Tool failed", "Bir araç hatayla bittiğinde.", "When a tool call fails."),
  PostToolBatch: info("tools", "Araç grubu bitti", "Tool batch finished", "Paralel araçların hepsi bittiğinde.", "When a batch of parallel tools finishes."),
  PreSkillShellCommand: info("tools", "Skill komutu", "Skill command", "Bir skill'in kabuk komutu çalışmadan önce.", "Before a skill's shell command runs."),
  PermissionRequest: {
    group: "permission",
    tr: {
      label: "Onay istedi",
      what: "Onayla / Reddet düğmeleri, \"onay bekliyor\" işareti ve onay bildirimi.",
      off: "Onaylar yalnız terminalden verilir; onay bildirimi gelmez.",
    },
    en: {
      label: "Asked for approval",
      what: "Approve / Deny buttons, the waiting-for-approval mark and its notification.",
      off: "Approvals only in the terminal; no approval notification.",
    },
  },
  PermissionDenied: info("permission", "Otomatik ret", "Auto-denied", "Otomatik mod bir aracı reddettiğinde.", "When auto mode denies a tool call."),
  Notification: {
    group: "notification",
    tr: { label: "Claude bildirimi", what: "\"Girdi bekliyorum\" ve \"izin istiyorum\" haberleri.", off: "Bazı \"sıra sizde\" ve onay durumları kaçar." },
    en: { label: "Claude notification", what: "\"Waiting for input\" and \"needs permission\" messages.", off: "Some your-turn and approval states are missed." },
  },
  SubagentStart: info("agents", "Alt ajan başladı", "Subagent started", "Bir alt ajan başladığında.", "When a subagent starts."),
  SubagentStop: info("agents", "Alt ajan bitti", "Subagent finished", "Bir alt ajan bittiğinde.", "When a subagent finishes."),
  TaskCreated: info("agents", "Görev oluşturuldu", "Task created", "Görev listesine iş eklendiğinde.", "When a task is created."),
  TaskCompleted: info("agents", "Görev tamamlandı", "Task completed", "Bir görev tamamlandığında.", "When a task is completed."),
  TeammateIdle: info("agents", "Takım üyesi boşta", "Teammate idle", "Ajan takımında bir üye boşa çıktığında.", "When an agent-team teammate goes idle."),
  PreCompact: info("compact", "Sıkıştırma başlıyor", "Compaction starting", "Konuşma sıkıştırılmadan önce.", "Before the conversation is compacted."),
  PostCompact: info("compact", "Sıkıştırma bitti", "Compaction finished", "Konuşma sıkıştırıldıktan sonra.", "After the conversation is compacted."),
  PreModelSwitch: info("model", "Model değişecek", "Model switching", "Model değiştirilmeden önce.", "Before the model is switched."),
  PostModelSwitch: info("model", "Model değişti", "Model switched", "Model değiştikten sonra.", "After the model changes."),
  CwdChanged: info("files", "Klasör değişti", "Folder changed", "Çalışma klasörü değiştiğinde.", "When the working folder changes."),
  DirectoryAdded: info("files", "Klasör eklendi", "Folder added", "/add-dir ile klasör eklendiğinde.", "When a folder is added with /add-dir."),
  FileChanged: info("files", "Dosya değişti", "File changed", "İzlenen bir dosya diskte değiştiğinde.", "When a watched file changes on disk."),
  WorktreeRemove: info("files", "Worktree silindi", "Worktree removed", "Bir worktree kaldırıldığında.", "When a worktree is removed."),
  Elicitation: info("mcp", "MCP girdi istiyor", "MCP asks for input", "Bir MCP sunucusu sizden bilgi istediğinde.", "When an MCP server asks you for input."),
  ElicitationResult: info("mcp", "MCP girdisi yanıtlandı", "MCP input answered", "MCP isteği yanıtlandığında.", "When an MCP request is answered."),
  WorktreeCreate: {
    group: "locked",
    tr: {
      label: "Worktree oluşturma",
      what: "Bağlanırsa worktree açma işi hook'a geçer; AgentCastle'ın hook'u yol döndürmediği için worktree açılamaz.",
      off: "",
    },
    en: {
      label: "Worktree create",
      what: "If registered, the hook takes over worktree creation; AgentCastle's hook returns no path, so worktrees would fail.",
      off: "",
    },
  },
  MessageDisplay: {
    group: "locked",
    tr: { label: "Mesaj gösterimi", what: "Ekrana yazılan her parçada çalışır; terminali yavaşlatır.", off: "" },
    en: { label: "Message display", what: "Runs for every streamed chunk; it would slow the terminal down.", off: "" },
  },
  Setup: {
    group: "locked",
    tr: { label: "Kurulum", what: "Yalnız --init ile başlatılan ekransız çalışmalarda tetiklenir; buradaki oturumlarda hiç çalışmaz.", off: "" },
    en: { label: "Setup", what: "Fires only in headless runs started with --init; never in sessions here.", off: "" },
  },
};

export const groupOrder: HookGroup[] = [
  "session",
  "message",
  "tools",
  "permission",
  "notification",
  "agents",
  "compact",
  "model",
  "files",
  "mcp",
  "locked",
];

const groupNames: Record<HookGroup, { tr: string; en: string }> = {
  session: { tr: "Oturum", en: "Session" },
  message: { tr: "Mesaj", en: "Message" },
  tools: { tr: "Araçlar", en: "Tools" },
  permission: { tr: "İzin", en: "Permission" },
  notification: { tr: "Bildirim", en: "Notification" },
  agents: { tr: "Alt ajan ve görev", en: "Subagents and tasks" },
  compact: { tr: "Sıkıştırma", en: "Compaction" },
  model: { tr: "Model", en: "Model" },
  files: { tr: "Dosya ve klasör", en: "Files and folders" },
  mcp: { tr: "MCP", en: "MCP" },
  locked: { tr: "Kilitli (açılamaz)", en: "Locked (cannot be turned on)" },
};

export function groupName(group: HookGroup): string {
  return groupNames[group][language()];
}

export function hookGroup(name: string): HookGroup {
  return texts[name]?.group ?? "session";
}

export function hookText(name: string): Text {
  const entry = texts[name];
  return entry ? entry[language()] : { label: name, what: "", off: "" };
}

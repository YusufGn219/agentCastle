import { t } from "./strings";

type Risk = "delete" | "network" | "dynamic" | "registry" | "process";

const RULES: [Risk, RegExp][] = [
  ["delete", /\bRemove-Item\b|\bClear-Content\b|\bRemove-ItemProperty\b|::Delete\(|\.Delete\(\)/i],
  ["network", /\bInvoke-WebRequest\b|\bInvoke-RestMethod\b|\bStart-BitsTransfer\b|\b(iwr|irm)\s|\b(curl|wget)(\.exe)?\s+(-|http|\$)|System\.Net\./i],
  ["dynamic", /\bInvoke-Expression\b|\biex\b|-EncodedCommand\b|FromBase64String/i],
  ["registry", /\b(Set|New)-ItemProperty\b|HKLM:|HKCU:|\breg(\.exe)?\s+(add|delete)\b/i],
  ["process", /\bStart-Process\b/i],
];

function riskText(risk: Risk): string {
  switch (risk) {
    case "delete":
      return t.hookRiskDelete;
    case "network":
      return t.hookRiskNetwork;
    case "dynamic":
      return t.hookRiskDynamic;
    case "registry":
      return t.hookRiskRegistry;
    default:
      return t.hookRiskProcess;
  }
}

export function ScriptRisks({ script }: { script: string }) {
  const found = RULES.filter(([, pattern]) => pattern.test(script)).map(([risk]) => risk);
  if (found.length === 0) return null;
  return (
    <div className="hook-risk" role="alert">
      <b>{t.hookRiskTitle}</b>
      <ul>
        {found.map((risk) => (
          <li key={risk}>{riskText(risk)}</li>
        ))}
      </ul>
      <span>{t.hookRiskHint}</span>
    </div>
  );
}

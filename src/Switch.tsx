export function Switch({ on, disabled, label, onChange }: { on: boolean; disabled?: boolean; label: string; onChange: (on: boolean) => void }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      disabled={disabled}
      className={`switch${on ? " on" : ""}`}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => onChange(!on)}
    >
      <span className="switch-knob" />
    </button>
  );
}

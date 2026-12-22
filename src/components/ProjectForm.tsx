import { FormEvent, KeyboardEvent, useState } from "react";
import type { Strings } from "../i18n";
import type { ProjectView } from "../types";

export interface ProjectFormValues {
  name: string;
  nextStep: string;
  url: string;
  dueAt: number | null;
}

interface ProjectFormProps {
  initial?: ProjectView | null;
  t: Strings;
  onSave: (values: ProjectFormValues) => Promise<void>;
  onCancel: () => void;
}

function toDateInputValue(ts: number | null | undefined): string {
  if (!ts) return "";
  const d = new Date(ts * 1000);
  const yyyy = String(d.getFullYear());
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  return `${yyyy}-${mm}-${dd}`;
}

function dateInputToEndOfDaySecs(val: string): number | null {
  const trimmed = val.trim();
  if (!trimmed) return null;
  const parts = trimmed.split("-").map(Number);
  if (parts.length !== 3 || parts.some(Number.isNaN)) return null;
  const d = new Date(parts[0], parts[1] - 1, parts[2], 23, 59, 59);
  return Math.floor(d.getTime() / 1000);
}

export function ProjectForm({ initial, t, onSave, onCancel }: ProjectFormProps) {
  const [name, setName] = useState(initial?.name ?? "");
  const [nextStep, setNextStep] = useState(initial?.nextStep ?? "");
  const [url, setUrl] = useState(initial?.url ?? "");
  const [dueDate, setDueDate] = useState(() => toDateInputValue(initial?.dueAt));
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    setSaving(true);
    try {
      await onSave({
        name,
        nextStep,
        url,
        dueAt: dateInputToEndOfDaySecs(dueDate),
      });
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  }

  function handleKeyDown(e: KeyboardEvent<HTMLFormElement>) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onCancel();
    }
  }

  return (
    <form className="proj-form" onSubmit={handleSubmit} onKeyDown={handleKeyDown}>
      <div className="proj-form-head">
        {initial ? t.editProjectTitle : t.newProjectTitle}
      </div>

      <div className="proj-form-row">
        <label htmlFor="proj-name-input">{t.projectNameLabel}</label>
        <input
          id="proj-name-input"
          className="text-input"
          type="text"
          autoFocus
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder={t.projectNamePlaceholder}
          autoComplete="off"
        />
      </div>

      <div className="proj-form-row">
        <label htmlFor="proj-next-input">{t.nextStepLabel}</label>
        <input
          id="proj-next-input"
          className="text-input"
          type="text"
          value={nextStep}
          onChange={(e) => setNextStep(e.target.value)}
          placeholder={t.nextStepPlaceholder}
          autoComplete="off"
        />
      </div>

      <div className="proj-form-grid">
        <div className="proj-form-row">
          <label htmlFor="proj-url-input">{t.linkLabel}</label>
          <input
            id="proj-url-input"
            className="text-input"
            type="text"
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            placeholder="https://..."
            spellCheck={false}
            autoComplete="off"
          />
        </div>

        <div className="proj-form-row">
          <label htmlFor="proj-due-input">{t.dueLabel}</label>
          <input
            id="proj-due-input"
            className="text-input"
            type="date"
            value={dueDate}
            onChange={(e) => setDueDate(e.target.value)}
          />
        </div>
      </div>

      {error && (
        <p className="proj-form-err" role="alert">
          {error}
        </p>
      )}

      <div className="proj-form-actions">
        <button type="button" className="btn-flat" onClick={onCancel}>
          {t.cancel}
        </button>
        <button type="submit" className="btn-flat primary" disabled={saving}>
          {t.save}
        </button>
      </div>
    </form>
  );
}

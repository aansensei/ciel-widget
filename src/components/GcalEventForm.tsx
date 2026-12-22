import { FormEvent, KeyboardEvent, useState } from "react";
import type { Strings } from "../i18n";
import type { CalendarProvider, GcalEvent } from "../types";

export interface GcalFormValues {
  title: string;
  dateKey: string;
  startTime: string;
  provider: CalendarProvider;
}

interface GcalEventFormProps {
  initial?: GcalEvent | null;
  t: Strings;
  /** Connected accounts a new event can go to. */
  providers: CalendarProvider[];
  onSave: (values: GcalFormValues) => Promise<void>;
  onDelete?: () => Promise<void>;
  onCancel: () => void;
}

function todayDateKey(): string {
  const d = new Date();
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export function GcalEventForm({
  initial,
  t,
  providers,
  onSave,
  onDelete,
  onCancel,
}: GcalEventFormProps) {
  const [title, setTitle] = useState(initial?.title ?? "");
  const [dateKey, setDateKey] = useState(initial?.dateKey ?? todayDateKey());
  const [startTime, setStartTime] = useState(initial?.startTime ?? "");
  const [provider, setProvider] = useState<CalendarProvider>(providers[0] ?? "google");
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    setBusy(true);
    try {
      await onSave({ title, dateKey, startTime, provider });
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleDeleteClick() {
    if (!onDelete) return;
    if (!confirmDelete) {
      setConfirmDelete(true);
      return;
    }
    setError(null);
    setBusy(true);
    try {
      await onDelete();
    } catch (err) {
      setError(String(err));
      setConfirmDelete(false);
    } finally {
      setBusy(false);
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
        {initial ? t.gcalEditEvent : t.gcalNewEvent}
      </div>

      <div className="proj-form-row">
        <label htmlFor="gcal-title-input">{t.gcalTitleLabel}</label>
        <input
          id="gcal-title-input"
          className="text-input"
          type="text"
          autoFocus
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          autoComplete="off"
        />
      </div>

      <div className="proj-form-grid">
        <div className="proj-form-row">
          <label htmlFor="gcal-date-input">{t.gcalDateLabel}</label>
          <input
            id="gcal-date-input"
            className="text-input"
            type="date"
            value={dateKey}
            onChange={(e) => setDateKey(e.target.value)}
          />
        </div>
        <div className="proj-form-row">
          <label htmlFor="gcal-time-input">{t.gcalTimeLabel}</label>
          <input
            id="gcal-time-input"
            className="text-input"
            type="time"
            value={startTime}
            onChange={(e) => setStartTime(e.target.value)}
          />
        </div>
      </div>

      {!initial && providers.length > 1 && (
        <div className="segmented" role="radiogroup" aria-label={t.calendarPick}>
          {providers.map((option) => (
            <button
              key={option}
              type="button"
              role="radio"
              aria-checked={provider === option}
              className={`seg-btn ${provider === option ? "is-selected" : ""}`}
              onClick={() => setProvider(option)}
            >
              {option === "google" ? "Google" : "Outlook"}
            </button>
          ))}
        </div>
      )}

      {error && (
        <p className="proj-form-err" role="alert">
          {error}
        </p>
      )}

      <div className="proj-form-actions">
        {initial && onDelete && (
          <button
            type="button"
            className="btn-flat danger"
            style={{ marginRight: "auto" }}
            disabled={busy}
            onClick={() => void handleDeleteClick()}
          >
            {confirmDelete ? t.gcalConfirmDelete : t.gcalDelete}
          </button>
        )}
        <button type="button" className="btn-flat" onClick={onCancel}>
          {t.cancel}
        </button>
        <button type="submit" className="btn-flat primary" disabled={busy}>
          {t.save}
        </button>
      </div>
    </form>
  );
}

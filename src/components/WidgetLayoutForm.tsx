import { invoke } from "@tauri-apps/api/core";
import { SECTIONS, WIDGET_SIZES, type AppSnapshot, type Section, type WidgetSize } from "../types";
import type { Strings } from "../i18n";
import { PillSizeForm } from "./PillSizeForm";

export function WidgetLayoutForm({ snapshot, t }: { snapshot: AppSnapshot; t: Strings }) {
  const sizeNames: Record<WidgetSize, string> = {
    large: t.sizeLarge,
    medium: t.sizeMedium,
    small: t.sizeSmall,
    mini: t.sizeMini,
  };
  const sectionNames: Record<Section, string> = {
    action: t.secAction,
    agents: t.justFinished,
    upcoming: t.next,
    projects: t.inProgress,
    quota: t.quotaLeft,
  };

  return (
    <>
      <div className="field">
        <span className="field-label">{t.sizeLabel}</span>
        <div className="segmented is-four" role="radiogroup" aria-label={t.sizeLabel}>
          {WIDGET_SIZES.map((size) => (
            <button
              key={size}
              type="button"
              role="radio"
              aria-checked={snapshot.widgetSize === size}
              className={`seg-btn ${snapshot.widgetSize === size ? "is-selected" : ""}`}
              onClick={() => void invoke("set_widget_size", { size })}
            >
              {sizeNames[size]}
            </button>
          ))}
        </div>
      </div>

      {snapshot.widgetSize === "mini" ? (
        <p className="field-msg">{t.sizeMiniHint}</p>
      ) : (
        <div className="field">
          <span className="field-label">{t.showLabel}</span>
          <div className="card">
            {SECTIONS.map((section) => {
              const visible = !snapshot.hiddenSections.includes(section);
              return (
                <div className="toggle-row" key={section}>
                  <div className="t">
                    <p>{sectionNames[section]}</p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={visible}
                    aria-label={sectionNames[section]}
                    className={`switch ${visible ? "is-on" : ""}`}
                    onClick={() => void invoke("set_section_visible", { section, visible: !visible })}
                  />
                </div>
              );
            })}
          </div>
        </div>
      )}

      <PillSizeForm snapshot={snapshot} t={t} />

      <div className="card">
        <div className="toggle-row">
          <div className="t">
            <p>{t.sceneMotion}</p>
            <small>{t.sceneMotionHint}</small>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={snapshot.sceneMotion}
            aria-label={t.sceneMotion}
            className={`switch ${snapshot.sceneMotion ? "is-on" : ""}`}
            onClick={() => void invoke("set_scene_motion", { enabled: !snapshot.sceneMotion })}
          />
        </div>
      </div>
    </>
  );
}

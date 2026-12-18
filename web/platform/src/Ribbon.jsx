import React, { useCallback, useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import RibbonTab from "./blueprint/ribbon/RibbonTab";
import RibbonGroup from "./blueprint/ribbon/RibbonGroup";
import RibbonButton from "./blueprint/ribbon/RibbonButton";
import RibbonButtonStack from "./blueprint/ribbon/RibbonButtonStack";
import { werkplek } from "./werkplek.js";

// The ribbon of the page: the Blueprint's (its tabs with the frame that slides to the tab shown,
// its groups and its buttons), with the tabs and the content this page gives it. The icons are
// the OpenAEC B2 icons, from public/icons/platform.svg (icons.mjs makes it).

// In the werkplek the sprite is in the page itself (see werkplek.js): a sandboxed page may not use
// the icons of another document, not even one of its own files.
const SPRITE = werkplek ? "" : `${import.meta.env.BASE_URL}icons/platform.svg`;

/** A B2 icon as markup for a ribbon button: both sizes, the ribbon's styles show the right one. */
export function b2(id) {
  return (
    `<svg class="oa-icon oa-b2-24" aria-hidden="true"><use href="${SPRITE}#i24-${id}"/></svg>` +
    `<svg class="oa-icon oa-b2-16" aria-hidden="true"><use href="${SPRITE}#i16-${id}"/></svg>`
  );
}

/** One B2 icon on its own. */
export function Icon({ id, size = 16 }) {
  return (
    <svg className="oa-icon" width={size} height={size} aria-hidden="true">
      <use href={`${SPRITE}#i${size <= 16 ? 16 : 24}-${id}`} />
    </svg>
  );
}

export const Group = ({ name, children }) => <RibbonGroup label={name}>{children}</RibbonGroup>;
export const Column = RibbonButtonStack;
export const Large = ({ icon, label, title, disabled, on, onClick }) => <RibbonButton icon={b2(icon)} label={label} title={title} disabled={disabled} active={on} onClick={onClick} />;
export const Small = ({ icon, label, title, disabled, onClick }) => <RibbonButton icon={b2(icon)} label={label} title={title} size="small" disabled={disabled} onClick={onClick} />;

/** A switch of the ribbon with a tick: what shows, on or off. */
export function Tick({ label, checked, disabled, onChange }) {
  return (
    <label className={disabled ? "ribbon-tick disabled" : "ribbon-tick"}>
      <input type="checkbox" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      <span>{label}</span>
    </label>
  );
}

// Keep each command with the page that owns its data and permissions.
export const RibbonTarget = React.createContext(null);
export function PageTools({ children }) {
  const target = React.useContext(RibbonTarget);
  return target ? createPortal(children, target) : null;
}

export default function Ribbon({ tabs, tab, onTab, children, toolsRef }) {
  const tabsRef = useRef(null);
  const panel = useRef(null);
  React.useLayoutEffect(() => {
    panel.current.scrollLeft = 0;
  }, [tab]);
  const borderRef = useRef(null);
  const gapRef = useRef(null);
  // the frame around the tab shown, as the Blueprint's ribbon draws it
  const highlight = useCallback(() => {
    const [tabsEl, borderEl, gapEl] = [tabsRef.current, borderRef.current, gapRef.current];
    if (!tabsEl || !borderEl || !gapEl) return;
    const active = tabsEl.querySelector(".ribbon-tab.active");
    if (!active) {
      borderEl.style.opacity = gapEl.style.opacity = "0";
      return;
    }
    const outer = tabsEl.getBoundingClientRect();
    const box = active.getBoundingClientRect();
    Object.assign(borderEl.style, { opacity: "1", left: `${tabsEl.scrollLeft + box.left - outer.left}px`, top: `${box.top - outer.top}px`, width: `${box.width}px`, height: `${box.height}px` });
    Object.assign(gapEl.style, { opacity: "1", left: `${tabsEl.scrollLeft + box.left - outer.left + 1}px`, width: `${box.width - 2}px` });
  }, []);
  useEffect(() => {
    const active = tabsRef.current?.querySelector(".ribbon-tab.active");
    active?.scrollIntoView({ block: "nearest", inline: "nearest" });
    highlight();
    const frame = requestAnimationFrame(highlight);
    return () => cancelAnimationFrame(frame);
  }, [tab, tabs.length, highlight]);
  useEffect(() => {
    const resize = new ResizeObserver(highlight);
    resize.observe(tabsRef.current);
    return () => resize.disconnect();
  }, [highlight]);

  return (
    <div className="ribbon-container">
      <div className="ribbon-tabs" ref={tabsRef}>
        {tabs.map((t) => (
          <RibbonTab key={t.id} label={t.name} isActive={t.id === tab} onClick={() => onTab(t.id)} />
        ))}
        <div className="ribbon-tab-border" ref={borderRef} />
        <div className="ribbon-tab-gap" ref={gapRef} />
      </div>
      <div className="ribbon-content-wrapper">
        <div className="ribbon-content-panel" ref={panel}>
          <div className="ribbon-content">
            <div className="ribbon-groups">
              {children}
              {toolsRef && <div className="page-tools" ref={toolsRef} />}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

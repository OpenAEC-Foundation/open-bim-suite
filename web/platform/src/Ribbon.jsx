import React from "react";

// The ribbon of the page, as the suite has one: tabs, and under them the groups of the tab shown,
// each with its name under it. A group holds large buttons (an icon over its name), a column of
// small ones, or switches with a tick.

const ICONS = {
  fit: <><path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" /><rect x="8" y="8" width="8" height="8" rx="1" /></>,
  iso: <><path d="M12 3l9 4.5v9L12 21l-9-4.5v-9z" /><path d="M12 12l9-4.5M12 12v9M12 12L3 7.5" /></>,
  top: <><path d="M12 3l9 4.5-9 4.5-9-4.5z" fill="currentColor" fillOpacity="0.3" /><path d="M3 7.5v9l9 4.5 9-4.5v-9" /><path d="M12 12v9" /></>,
  front: <><path d="M3 7.5l9-4.5 9 4.5" /><path d="M3 7.5v9l9 4.5v-9z" fill="currentColor" fillOpacity="0.3" /><path d="M21 7.5v9l-9 4.5" /><path d="M3 7.5l9 4.5 9-4.5" /></>,
  target: <><circle cx="12" cy="12" r="3" /><path d="M12 2v5M12 17v5M2 12h5M17 12h5" /></>,
  map: <><path d="M3 6l6-2 6 2 6-2v14l-6 2-6-2-6 2z" /><path d="M9 4v14M15 6v14" /></>,
  surroundings: <><path d="M3 21V10l5-3 5 3v11M13 21V6l4-2 4 2v15" /><path d="M2 21h20M7 13v2M7 17v1M17 9v2M17 13v2M17 17v1" /></>,
  hide: <><path d="M3 3l18 18" /><path d="M10.6 5.1A10 10 0 0 1 12 5c6.5 0 10 7 10 7a17 17 0 0 1-3.2 4.2M6.6 6.6C3.8 8.4 2 12 2 12s3.5 7 10 7a9.6 9.6 0 0 0 5.4-1.6" /></>,
  isolate: <><circle cx="12" cy="12" r="3" /><path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z" /></>,
  showall: <><path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z" /><path d="M9 12l2 2 4-4" /></>,
  box: <><path d="M12 3l8 4v10l-8 4-8-4V7z" /><path d="M4 7l8 4 8-4M12 11v10" /><path d="M2 14h4M18 14h4" strokeDasharray="2 2" /></>,
  reset: <><path d="M4 12a8 8 0 1 0 3-6.2" /><path d="M4 4v5h5" /></>,
  check: <><path d="M9 3h6v4H9z" /><path d="M7 5H5v16h14V5h-2" /><path d="M9 14l2 2 4-4" /></>,
  users: <><circle cx="9" cy="8" r="3.5" /><path d="M2.5 20a6.5 6.5 0 0 1 13 0" /><path d="M16 4.6a3.5 3.5 0 0 1 0 6.8M18 14.5a6.5 6.5 0 0 1 3.5 5.5" /></>,
  save: <><path d="M5 3h10l4 4v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z" /><path d="M7 3v5h7V3" /><rect x="7" y="13" width="10" height="8" rx="1" /></>,
  link: <><path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1" /><path d="M14 10a4 4 0 0 0-5.7 0l-3 3A4 4 0 0 0 11 18.700l1-1" /></>,
};

export function Icon({ name, size = 22 }) {
  return (
    <svg viewBox="0 0 24 24" width={size} height={size} fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {ICONS[name]}
    </svg>
  );
}

export function Large({ icon, label, title, disabled, on, onClick }) {
  return (
    <button className={on ? "rb large on" : "rb large"} title={title ?? label} disabled={disabled} onClick={onClick}>
      <Icon name={icon} />
      <span>{label}</span>
    </button>
  );
}

export function Small({ icon, label, title, disabled, onClick }) {
  return (
    <button className="rb small" title={title ?? label} disabled={disabled} onClick={onClick}>
      <Icon name={icon} size={16} />
      <span>{label}</span>
    </button>
  );
}

export function Tick({ label, checked, disabled, onChange }) {
  return (
    <label className={disabled ? "rb tick off" : "rb tick"}>
      <input type="checkbox" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      <span>{label}</span>
    </label>
  );
}

export const Column = ({ children }) => <div className="rb-column">{children}</div>;

export function Group({ name, children }) {
  return (
    <section className="rb-group">
      <div className="rb-body">{children}</div>
      <div className="rb-name">{name}</div>
    </section>
  );
}

export default function Ribbon({ tabs, tab, onTab, children }) {
  return (
    <div className="ribbon">
      <nav className="rb-tabs" aria-label="Lint">
        {tabs.map((t) => (
          <button key={t.id} className={t.id === tab ? "on" : ""} onClick={() => onTab(t.id)}>
            {t.name}
          </button>
        ))}
      </nav>
      <div className="rb-groups" role="toolbar">
        {children}
      </div>
    </div>
  );
}

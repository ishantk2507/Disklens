import {
  HealthDetails,
  Health,
  Breakdown,
  SmartScan,
  useHealth,
} from "./Overview";
import { Pager, windowAction, useNotchMotion } from "./Notch";
import { Locations } from "./Locations";
import { X, Minus } from "lucide-react";
import React, { useState, useEffect } from "react";
import {
  ChartPie,
  ChevronDown,
  ChevronUp,
  ChevronRight,
  Folder,
  RefreshCw,
  ShieldCheck,
  SlidersHorizontal,
  Globe,
  Box,
  Clock,
  Code,
} from "lucide-react";
type Item = { id: number; path: string; kind: string; bytes: number };
type Plan = { files: Item[]; token: number; blocked: number; active: string[] };
const rules = [
  ["Chrome cache", "Closed browser · cached web content over a day old", Globe],
  ["Edge cache", "Closed browser · cached web content over a day old", Globe],
  [
    "Rust build cache",
    "Idle Cargo projects · incremental output over a day old",
    Box,
  ],
  [
    "Python bytecode",
    "Compiled files over a day old with matching source",
    Code,
  ],
  ["Temporary files", "Local Temp · .tmp files at least 14 days old", Clock],
] as const;
const colors = ["blue", "orange", "violet", "teal", "slate"];
const total = (files: Item[]) => files.reduce((a, b) => a + b.bytes, 0);
function Group({ files, rule, excluded, toggle, fmt }: any) {
  const [expanded, set] = useState(false),
    [limit, more] = useState(25);
  const [name, hint, Icon] = rule;
  const selected = files.filter((f: Item) => !excluded.has(f.id));
  return (
    <div>
      <div className="clean-row">
        <input
          type="checkbox"
          aria-label={name}
          checked={!!selected.length}
          ref={(e) => {
            if (e)
              e.indeterminate =
                selected.length > 0 && selected.length < files.length;
          }}
          onChange={() => toggle(files, selected.length === files.length)}
        />
        <button
          className="category"
          aria-expanded={expanded}
          onClick={() => set(!expanded)}
        >
          <Icon />
          <div className="fill">
            {name}
            <small>{hint}</small>
          </div>
          <small>
            {selected.length.toLocaleString("en-US")} /{" "}
            {files.length.toLocaleString("en-US")}
          </small>
          <b>{fmt(total(selected))}</b>
          {expanded ? <ChevronDown /> : <ChevronRight />}
        </button>
      </div>
      {expanded && (
        <div className="paths">
          {files.slice(0, limit).map((f: Item) => (
            <label key={f.id}>
              <input
                type="checkbox"
                checked={!excluded.has(f.id)}
                onChange={() => toggle([f], !excluded.has(f.id))}
              />
              <span className="fill">{f.path}</span>
              {fmt(f.bytes)}
            </label>
          ))}
          {limit < files.length && (
            <button onClick={() => more(limit + 25)}>Show more</button>
          )}
        </div>
      )}
    </div>
  );
}
export function Panel({
  children,
  progress,
  filter,
  scan,
  go,
  page,
  busy,
  path,
  disk,
  drives,
  run,
  choose,
  settings,
  dismiss,
  details,
  call,
  fmt,
  B,
  E,
  done,
  cancel,
  error,
  open,
}: any) {
  const [plan, setPlan] = useState<Plan>(),
    [excluded, exclude] = useState(new Set<number>()),
    [menu, M] = useState(false),
    [rows, R] = useState<any[]>([]),
    [loading, L] = useState(false);
  useEffect(() => {
    let stale = false;
    setPlan(undefined);
    exclude(new Set());
    R([]);
    L(!!scan);
    if (!scan) return;
    const generation = scan.generation;
    call("list", { generation, path: scan.path, scope: "folder", sort: "Size" })
      .then((v: any) => {
        if (!stale) R(v.rows);
      })
      .catch((e: any) => {
        if (!stale) E(String(e));
      });
    call("prepare", { generation })
      .then((v: Plan) => {
        if (!stale) setPlan(v);
      })
      .catch((e: any) => {
        if (!stale) E(String(e));
      })
      .finally(() => {
        if (!stale) L(false);
      });
    return () => {
      stale = true;
    };
  }, [scan]);
  const [review, showReview] = useState(false);
  useEffect(() => {
    showReview(false);
  }, [scan]);
  const stage = React.useRef<HTMLDivElement>(null);
  const { dock, phase, mini, fold, expand } = useNotchMotion(
    stage,
    E,
    busy === "Reviewing cleanup" || busy === "Revalidating copies",
    dismiss,
  );
  useEffect(() => {
    if (mini) M(false);
  }, [mini]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (
        document.querySelector(".shade") ||
        busy === "Reviewing cleanup" ||
        busy === "Revalidating copies"
      )
        return;
      if (e.key === "Escape") {
        const popover = document.querySelector<HTMLButtonElement>(
          '.drive-status button[aria-expanded="true"]',
        );
        if (popover) {
          health.S(false);
          return;
        }
        if (menu) M(false);
        else if (mini) expand();
        else fold();
      }
      if (e.ctrlKey && e.key.toLowerCase() === "o" && !busy) {
        e.preventDefault();
        expand();
        M(true);
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [mini, menu, busy]);
  const files = React.useMemo(() => plan?.files || [], [plan]);
  const selected = React.useMemo(
    () => files.filter((f) => !excluded.has(f.id)),
    [files, excluded],
  );
  const groups = React.useMemo(
    () =>
      rules
        .map((rule) => ({
          rule,
          items: files.filter((f) => f.kind === rule[0]),
        }))
        .filter((g) => g.items.length)
        .sort(
          (a, b) =>
            Number(a.rule[0] === "Temporary files") -
              Number(b.rule[0] === "Temporary files") ||
            total(b.items) - total(a.items),
        ),
    [files],
  );
  function toggle(items: Item[], skip: boolean) {
    const next = new Set(excluded);
    for (const f of items)
      if (skip) next.add(f.id);
      else next.delete(f.id);
    exclude(next);
  }
  async function clean() {
    if (!plan || busy || !selected.length) return;
    B("Reviewing cleanup");
    E("");
    try {
      const result = await call("maintain", {
        generation: scan.generation,
        token: plan.token,
        ids: selected.map((f) => f.id),
      });
      if (!result.cancelled) done(result);
    } catch (e) {
      E(String(e));
    } finally {
      B("");
    }
  }
  const used = disk ? disk.total - disk.free : scan?.bytes || 0;
  const scale = Math.max(used, scan?.bytes || 0, 1);
  const top = rows.filter((r) => r.size).slice(0, 4);
  const countLabel = (n: number) =>
    n.toLocaleString("en-US") + (n === 1 ? " file" : " files");
  const selectedBytes = React.useMemo(() => total(selected), [selected]);
  const health = useHealth({ scan, path, call });
  useEffect(() => {
    health.S(false);
  }, [page, menu, mini]);
  const headline =
    busy ||
    (!scan
      ? "Select a location"
      : disk && disk.total
        ? Math.round((used * 100) / disk.total) + "% used"
        : fmt(scan.bytes) + " scanned");
  const compactText =
    busy === "Scanning"
      ? "Scanning · " + fmt(progress[2])
      : busy ||
        (error
          ? "Open DiskLens"
          : loading
            ? "Checking files…"
            : disk
              ? path.slice(0, 2) + " · " + fmt(disk.free) + " free"
              : headline);
  return (
    <div
      ref={stage}
      style={dock.style}
      data-edge={dock.place.edge}
      data-phase={phase}
      className={"stage " + (mini ? "folded" : "expanded")}
    >
      <div className="anchor" inert={!mini}>
        <button
          title="Click to expand · Drag to move"
          onPointerDown={dock.drag}
          className={"compact " + (busy || loading ? "working-now" : "")}
          onClick={(e) => {
            if (!e.detail || !dock.moved.current) expand();
          }}
        >
          <ChartPie />
          <span key={busy || "idle"}>
            {!busy && scan && health.warning
              ? "DiskLens · Drive warning"
              : !busy && scan && health.temp != null
                ? compactText + " · " + health.temp + " °C"
                : "DiskLens · " + compactText}
          </span>
          <ChevronDown />
        </button>
      </div>
      <div className="notch-shell" inert={phase !== "open"}>
        <div className="panel-header">
          <div className="header-left">
            <div
              className="drag"
              title="Drag to move · Double-click to reset"
              onPointerDown={dock.drag}
              onDoubleClick={dock.reset}
            >
              <span className="app-icon">
                <ChartPie />
              </span>
              <span className="brand-name">DiskLens</span>
            </div>
            <div className="drive-select-wrap">
              <button
                className="drive-pill"
                disabled={!!busy && busy !== "Scanning"}
                title={"Locations (Ctrl+O) · " + path}
                aria-expanded={menu}
                onClick={() => M(!menu)}
              >
                <span>
                  {disk
                    ? "Local Disk (" + path.slice(0, 2) + ")"
                    : path.split(/[\\/]/).pop() || "Choose"}
                </span>
                <ChevronDown />
              </button>
            </div>
          </div>
          <div className="header-right">
            <Pager {...{ stage, page, go }} disabled={!scan || !!busy} />
            <button
              title="Collapse (Esc)"
              className="collapse-btn"
              disabled={
                busy === "Reviewing cleanup" || busy === "Revalidating copies"
              }
              onClick={fold}
            >
              <ChevronUp />
            </button>
          </div>
        </div>
        {menu && (
          <Locations
            {...{ call, path, drives, fmt, run }}
            close={() => M(false)}
          />
        )}
        <div className="telemetry-panel">
          <div className="summary-section">
            <div className="summary-top">
              <div className="summary-headline-row">
                <span className="reclaim-headline">{headline}</span>
                <span title={path} className="disk-free-inline">
                  {disk ? fmt(disk.free) + " free of " + fmt(disk.total) : path}
                </span>
              </div>
              <div className="cta-group">
                <Health {...health} />
                {busy ? (
                  ["Scanning", "Comparing files"].includes(busy) && (
                    <button className="secondary-cta" onClick={cancel}>
                      Cancel
                    </button>
                  )
                ) : (
                  <>
                    <button
                      className="secondary-cta"
                      disabled={!path}
                      onClick={() => run()}
                    >
                      <RefreshCw />
                      {scan ? "Rescan" : "Scan"}
                    </button>
                  </>
                )}
              </div>
            </div>
            {used > 0 && (
              <>
                <div
                  className="storage-bar"
                  title="Approximate shares based on logical file sizes"
                >
                  {top.map((r, i) => (
                    <div
                      key={i}
                      className={"storage-seg seg-" + colors[i]}
                      style={{
                        width:
                          (((100 * r.size) / scale) * used) /
                            (disk?.total || used) +
                          "%",
                      }}
                    />
                  ))}
                  <div
                    className="storage-seg seg-slate"
                    style={{
                      width:
                        (100 *
                          (1 - top.reduce((a, r) => a + r.size, 0) / scale) *
                          used) /
                          (disk?.total || used) +
                        "%",
                    }}
                  />
                  <div className="storage-seg seg-free" />
                </div>
                <div className="storage-legend">
                  {top.map((r, i) => (
                    <button
                      key={i}
                      title={r.path + " · " + fmt(r.size)}
                      className="legend-item"
                      onClick={() => open(r)}
                      disabled={!!busy}
                    >
                      <i className={"legend-dot seg-" + colors[i]} />
                      <span>{r.name}</span>
                      {fmt(r.size)}
                    </button>
                  ))}
                  <span className="legend-item">
                    <i className="legend-dot seg-slate" />
                    {top.length ? "Other" : "Used"}
                  </span>
                  {disk && (
                    <span className="legend-item">
                      <i className="legend-dot seg-free" />
                      Free
                    </span>
                  )}
                </div>
              </>
            )}
          </div>
          <HealthDetails {...health} />
          {scan && page === 4 && (
            <div className="telemetry-strip">
              {[
                ["Files", scan.files.toLocaleString("en-US")],
                ["Folders", scan.dirs.toLocaleString("en-US")],
                ["Logical size", fmt(scan.bytes)],
                ["Scan time", (scan.ms / 1000).toFixed(2) + " s"],
              ].map(([name, value]) => (
                <div key={name} className="tele-cell">
                  <div className="tele-label">{name}</div>
                  <div className="tele-value">{value}</div>
                </div>
              ))}
            </div>
          )}
        </div>
        <div className="slide" key={page}>
          {error && <p role="alert">{error}</p>}
          {scan && !busy && page === 4 ? (
            <>
              <Breakdown {...{ scan, fmt, filter }} />
              <SmartScan key={scan.generation} {...{ scan, fmt, open }} />
              <div className="clean-list">
                <div className="cleanup-head">
                  <button
                    disabled={!files.length}
                    aria-expanded={review}
                    onClick={() => showReview(!review)}
                  >
                    {review ? <ChevronDown /> : <ChevronRight />}
                    <strong>Cleanup</strong>
                    <span>
                      {loading
                        ? "Checking files…"
                        : !plan
                          ? "Unavailable"
                          : files.length
                            ? fmt(selectedBytes) +
                              " selected · " +
                              countLabel(selected.length)
                            : "No eligible files"}
                    </span>
                  </button>
                  {files.length > 0 && (
                    <button
                      className="primary-cta"
                      disabled={!selected.length}
                      onClick={clean}
                    >
                      Clean selected
                    </button>
                  )}
                </div>
                {!review && files.length > 0 && (
                  <small>
                    {groups
                      .filter((g) => g.items.some((f) => !excluded.has(f.id)))
                      .map((g) => g.rule[0])
                      .join(" · ") || "Expand to choose files"}
                  </small>
                )}
                {review && (
                  <>
                    {files.length > 0 && (
                      <div className="selection">
                        <span>
                          {countLabel(selected.length)} · Estimated space after
                          emptying the Recycle Bin
                        </span>
                        <button
                          onClick={() => toggle(files, excluded.size === 0)}
                        >
                          {excluded.size ? "Select all" : "Clear all"}
                        </button>
                      </div>
                    )}
                    {!loading && plan && !files.length && (
                      <p>
                        Nothing matched the cache, build output or old temporary
                        file rules here.
                      </p>
                    )}
                    {groups.map(({ rule, items }) => (
                      <Group
                        key={rule[0]}
                        files={items}
                        {...{ rule, excluded, toggle, fmt }}
                      />
                    ))}
                  </>
                )}
                {!!plan?.blocked && (
                  <small>
                    Skipped {countLabel(plan.blocked)} associated with{" "}
                    {plan.active.join(", ")}. Close the relevant app and rescan.
                  </small>
                )}
              </div>
            </>
          ) : (
            <main key={page}>{children}</main>
          )}
        </div>
        <div className="panel-footer">
          <button
            className="engine-status"
            disabled={!scan || !!busy}
            onClick={details}
          >
            {scan
              ? "Scan details · " +
                scan.errors.toLocaleString("en-US") +
                " access errors"
              : "DiskLens 2.7.1"}
          </button>
          <span className="fill" />
          <ShieldCheck />
          Recycle Bin only
          <button
            disabled={
              !!busy && busy !== "Scanning" && busy !== "Comparing files"
            }
            title="Minimize to taskbar"
            onClick={() => windowAction("minimize")}
          >
            <Minus />
          </button>
          <button title="Scan settings" onClick={settings}>
            <SlidersHorizontal />
          </button>
          <button
            title="Exit DiskLens"
            disabled={
              busy === "Reviewing cleanup" || busy === "Revalidating copies"
            }
            onClick={() => windowAction("exit")}
          >
            <X />
          </button>
        </div>
      </div>
    </div>
  );
}

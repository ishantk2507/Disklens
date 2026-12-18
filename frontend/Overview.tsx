import React, { useState, useEffect } from "react";
import { Activity, ChevronDown, ChevronRight } from "lucide-react";
import { readings, type Smart, type DiskStatus } from "./telemetry";
type Usage = [string, number, number];
const names: Record<string, string> = {
  DevelopmentArtifacts: "Build artifacts",
  SourceCode: "Source code",
};

export function useHealth({
  path,
  call,
  scan,
}: {
  path: string;
  call: Function;
  scan: any;
}) {
  const drive = /^[a-z]:/i.test(path) ? path[0].toUpperCase() : "";
  const [os, setOS] = useState<DiskStatus | null>();
  const [native, setNative] = useState<Smart | null>();
  const [updated, time] = useState("");
  const [osTime, stamp] = useState("");
  const [show, S] = useState(false);
  useEffect(() => {
    let stale = false,
      timer: number,
      slow: number;
    setOS(undefined);
    setNative(undefined);
    time("");
    stamp("");
    S(false);
    if (!drive || !scan) return;
    const now = () => new Date().toLocaleTimeString("en-GB");
    const sample = async () => {
      const v: Smart | null = await call("smart", { drive }).catch(() => null);
      if (stale) return;
      setNative(v);
      time(v ? now() : "");
      timer = window.setTimeout(sample, 15000);
    };
    const windows = async () => {
      const v: DiskStatus | null = await call("health", { drive }).catch(
        () => null,
      );
      if (stale) return;
      setOS(v);
      stamp(v ? now() : "");
      slow = window.setTimeout(windows, v?.BusType === "NVMe" ? 300000 : 60000);
    };
    sample();
    windows();
    return () => {
      stale = true;
      clearTimeout(timer);
      clearTimeout(slow);
    };
  }, [drive, scan]);
  const metrics = readings(native, os);
  const waiting = native === undefined || (!native?.source && os === undefined);
  return {
    drive,
    scan,
    native,
    updated: native?.source || native?.temperature != null ? updated : osTime,
    show,
    S,
    waiting,
    ...metrics,
  };
}
type HealthProps = ReturnType<typeof useHealth>;
export function Health(h: HealthProps) {
  if (!h.scan || !h.drive) return null;
  return (
    <div className="drive-status">
      <button
        onClick={() => h.S(!h.show)}
        aria-expanded={h.show}
        title="Drive health and SMART readings"
      >
        <Activity
          className={
            h.warning
              ? "warn"
              : h.life !== undefined || h.status?.HealthStatus === "Healthy"
                ? "ok"
                : ""
          }
        />
        <strong>{h.waiting ? "Checking…" : h.label}</strong>
        {h.temp !== undefined && <span>{h.temp} °C</span>}
        {h.show ? <ChevronDown /> : <ChevronRight />}
      </button>
    </div>
  );
}
export function HealthDetails(h: HealthProps) {
  if (!h.scan || !h.show) return null;
  const d = h.native;
  const format = (n?: number | string) =>
    n == null ? "—" : BigInt(n).toLocaleString("en-US");
  const fields = [
    ["Temperature", h.temp == null ? "—" : h.temp + " °C"],
    ["SSD life left", h.life == null ? "—" : h.life + "%"],
    ["Power-on hours", format(h.hours)],
    ["Media errors", format(d?.errors)],
    ["Spare capacity", d?.spare == null ? "—" : d.spare + "%"],
    ["Host writes", d?.written == null ? "—" : d.written.toFixed(1) + " TB"],
    ["Power cycles", format(d?.cycles)],
    ["Unsafe shutdowns", format(d?.unsafe)],
  ];
  return (
    <section className="smart-details">
      <div className="smart-title">
        <strong>{h.status?.FriendlyName || h.drive + ":"}</strong>
        <span>
          {h.status
            ? [
                h.status.BusType,
                h.status.HealthStatus,
                h.status.OperationalStatus,
              ].join(" · ")
            : "Windows status unavailable"}
        </span>
      </div>
      {h.warning && <div role="alert">{h.alerts.join(" · ")}</div>}
      <div className="smart-grid">
        {fields.map(([k, v]) => (
          <div key={k}>
            {k}
            <b>{v}</b>
          </div>
        ))}
      </div>
      {h.projection ? (
        <details>
          <summary>Endurance estimate · {h.wear}% used</summary>
          <p>
            At the same average wear rate, roughly{" "}
            {h.projection.toLocaleString("en-US")} powered-on hours remain until
            the wear limit. This estimate is especially uncertain at low wear.
            It cannot predict when the drive will fail.
          </p>
        </details>
      ) : (
        <p>
          {h.life === 0 ? "Wear limit reached." : "Remaining time unavailable."}
        </p>
      )}
      <small>
        {d?.source ||
          (h.temp != null || h.wear != null
            ? "Windows storage sensors"
            : "SMART unavailable")}{" "}
        {d?.warning === 0 ? "· No critical warning" : ""}
        {h.updated ? " · " + h.updated : ""} · — means unavailable
      </small>
    </section>
  );
}
export function Breakdown({
  scan,
  fmt,
  filter,
}: {
  scan: any;
  fmt: Function;
  filter: Function;
}) {
  const [mode, set] = useState<"apps" | "types" | "extensions">("apps");
  const rows: Usage[] = React.useMemo(
    () =>
      [...scan[mode]]
        .sort((a, b) => b[1] - a[1])
        .filter((r) => r[1] > 0)
        .slice(0, 3),
    [scan, mode],
  );
  if (!rows.length) return null;
  return (
    <section className="breakdown">
      <div className="switcher">
        <strong>Space by</strong>
        {(["apps", "types", "extensions"] as const).map((k, i) => (
          <button key={k} aria-pressed={k === mode} onClick={() => set(k)}>
            {["Likely app", "File type", "Extension"][i]}
          </button>
        ))}
      </div>
      <div className="biggest" key={mode}>
        {rows.map(([name, bytes, count], i) => {
          const label =
            mode === "types"
              ? names[name] || name
              : mode === "apps"
                ? name
                : name
                  ? "." + name
                  : "No extension";
          const inner = (
            <>
              <span>{label}</span>
              <b>{fmt(bytes)}</b>
              <i>
                <em
                  style={{
                    width: (100 * bytes) / scan.bytes + "%",
                    background: [
                      "var(--seg-blue)",
                      "var(--seg-orange)",
                      "var(--seg-violet)",
                    ][i],
                  }}
                />
              </i>
            </>
          );
          const title =
            label +
            " · " +
            count.toLocaleString("en-US") +
            " files · " +
            ((100 * bytes) / scan.bytes).toFixed(1) +
            "% of logical size";
          return mode === "types" ? (
            <div key={name} title={title}>
              {inner}
            </div>
          ) : (
            <button
              key={name}
              title={title}
              onClick={() => filter(name || "(none)", mode === "apps")}
            >
              {inner}
            </button>
          );
        })}
      </div>
    </section>
  );
}

export function SmartScan({
  scan,
  fmt,
  open,
}: {
  scan: any;
  fmt: (size: number) => string;
  open: (item: any) => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const largest = scan.largest ?? [];
  const reviews = scan.reviews ?? [];
  if (!largest.length && !reviews.length) return null;
  return (
    <section className="smart-scan">
      <button
        className="smart-toggle"
        aria-expanded={expanded}
        onClick={() => setExpanded(!expanded)}
      >
        {expanded ? <ChevronDown /> : <ChevronRight />}
        <strong>Smart scan</strong>
        <span className="fill">
          {reviews.length
            ? reviews.length + " areas to review"
            : "Largest files to review"}
        </span>
      </button>
      {expanded && (
        <div className="smart-findings">
          {reviews.map((group: any) => (
            <details key={group.key}>
              <summary>
                {group.key} · {fmt(group.bytes)}
              </summary>
              <p>
                {group.count.toLocaleString()} files. {group.reason}
              </p>
              <button className="row" onClick={() => open(group.sample)}>
                <span className="fill">{group.sample.name}</span>
                {fmt(group.sample.size)}
                <ChevronRight />
              </button>
            </details>
          ))}
          {!!largest.length && (
            <>
              <h3>Largest individual files</h3>
              {largest.map((item: any) => (
                <button
                  className="row"
                  key={item.path}
                  title={item.path}
                  onClick={() => open(item)}
                >
                  <span className="fill">
                    {item.name}
                    {item.owner?.app && (
                      <small>Likely app · {item.owner.app}</small>
                    )}
                  </span>
                  <b>{fmt(item.size)}</b>
                  <ChevronRight />
                </button>
              ))}
            </>
          )}
          <p>
            Review suggestions use file paths, sizes, and modification dates.
            Cleanup eligibility is checked separately.
          </p>
        </div>
      )}
    </section>
  );
}

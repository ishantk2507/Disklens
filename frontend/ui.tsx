import { Cleaner, FileInfo } from "./Cleaner";
import React, { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import {
  HardDrive,
  Folder,
  File,
  ChartPie,
  Search,
  ArrowUp,
  ArrowUpDown,
  ArrowRight,
  SlidersHorizontal,
  ChevronDown,
  Trash2,
  ChevronRight,
  RefreshCw,
} from "lucide-react";
import "./ui.css";
import "./panel.css";
import { Panel } from "./Panel";
const call = async (action: string, args: any = {}) => {
  const dialog = ["folder", "maintain", "recycle"].includes(action);
  if (dialog) document.body.setAttribute("data-dialog", "");
  try {
    return await invoke<any>("request", { action, args });
  } finally {
    if (dialog) document.body.removeAttribute("data-dialog");
  }
};
const fmt = (v: number) => {
  let i = 0;
  while (v >= 1024 && i < 4) {
    v /= 1024;
    i++;
  }
  return (
    v.toLocaleString("en", { maximumFractionDigits: i ? 1 : 0 }) +
    " " +
    ["B", "KiB", "MiB", "GiB", "TiB"][i]
  );
};

const palette = ["#73b2ed", "#ed915e", "#b58aec", "#52cabb", "#8e9bac"];
const color = (i: number) => palette[Math.min(i, 4)];
const count = (n: number) => n.toLocaleString("en-US");
const label = (s: string) => s.replace(/([a-z])([A-Z])/g, "$1 $2");
const sum = (a: any[]) => a.reduce((n, x) => n + x.size, 0);
function Tree({ rows, open }: { rows: any[]; open: (r: any) => void }) {
  const entries = rows
    .filter((r) => r.size > 0)
    .slice(0, 12)
    .filter((r, _, all) => r.size >= sum(all) * 0.004);
  const total = sum(entries);
  if (!total) return <div className="empty">No files with a recorded size</div>;
  // Keep areas proportional. Group rows so the two big items get the first band.
  const bands =
    entries.length <= 3
      ? [entries]
      : [entries.slice(0, 2), entries.slice(2, 6), entries.slice(6)];
  // A very shallow final band is easier to read alongside the previous row.
  if (bands.length === 3 && sum(bands[2]) < total * 0.08)
    bands[1].push(...bands.pop()!);
  if (bands.length === 2 && sum(bands[1]) < total * 0.06)
    bands[0].push(...bands.pop()!);
  return (
    <div className="tree">
      {bands
        .filter((b) => b.length)
        .map((band, i) => (
          <div className="band" key={i} style={{ flex: sum(band) }}>
            {band.map((r) => (
              <button
                key={r.path}
                title={r.name + " · " + fmt(r.size)}
                className="tile"
                style={{ background: color(entries.indexOf(r)), flex: r.size }}
                onClick={() => open(r)}
              >
                <div>
                  <strong>{r.name}</strong>
                  <span>{fmt(r.size)}</span>
                </div>
              </button>
            ))}
          </div>
        ))}
    </div>
  );
}
function MapView({ scan, folder, list, open, showFiles, filter }: any) {
  const [mode, setMode] = useState("By folder");
  const entries =
    mode === "By folder"
      ? list.rows
      : (mode === "By type"
          ? [...scan.types].sort((a, b) => b[1] - a[1])
          : mode === "By app"
            ? scan.apps
            : scan.extensions
        ).map(([k, size, n]: any) => ({
          name:
            mode === "By type"
              ? label(k)
              : mode === "By app"
                ? k
                : k
                  ? "." + k
                  : "No extension",
          size,
          n,
          key: k,
        }));
  return (
    <>
      <div className="workspace">
        <div className="map">
          <div className="trail">
            {folder !== scan.path && (
              <button
                aria-label="Up one folder"
                onClick={() =>
                  list.parent && open({ dir: true, path: list.parent })
                }
              >
                <ArrowUp />
              </button>
            )}
            <button
              title="Browse this folder"
              className="location"
              onClick={showFiles}
            >
              {folder}
            </button>
          </div>
          <Tree rows={list.rows} open={open} />
        </div>
        <div className="rank">
          <label className="mode">
            {mode}
            <ChevronDown />
            <select
              aria-label="Group usage"
              value={mode}
              onChange={(e) => setMode(e.target.value)}
            >
              <option>By folder</option>
              <option>By app</option>
              <option>By type</option>
              <option>By extension</option>
            </select>
          </label>
          {entries.map((r: any, i: number) => {
            const Icon = r.dir ? Folder : File;
            const inner = (
              <>
                <Icon fill={color(i)} color={color(i)} />
                <span>{r.name}</span>
                <b>{fmt(r.size)}</b>
              </>
            );
            return mode === "By type" ? (
              <div
                key={r.name}
                className="entry"
                title={count(r.n) + " files in scan"}
              >
                {inner}
              </div>
            ) : (
              <button
                className="entry"
                key={r.path || r.name}
                title={
                  mode === "By app"
                    ? r.name + " · likely association, based on path"
                    : r.name
                }
                onClick={() =>
                  mode === "By folder"
                    ? open(r)
                    : filter(r.key || "(none)", mode === "By app")
                }
              >
                {inner}
              </button>
            );
          })}
          {mode === "By folder" && list.count > 100 && (
            <button onClick={showFiles}>
              All {count(list.count)} items <ChevronRight />
            </button>
          )}
          {mode !== "By folder" && <small>Entire scan</small>}
        </div>
      </div>
    </>
  );
}
function App() {
  const [app, setApp] = useState("");
  const [max, Z] = useState("");
  const [details, setDetails] = useState(false);
  const pending = React.useRef("");
  const scanning = React.useRef(false);
  const [drives, D] = useState<any[]>([]),
    [path, P] = useState(""),
    [workers, W] = useState(() =>
      Math.max(1, Math.min(64, Number(localStorage.getItem("workers")) || 12)),
    ),
    [settings, S] = useState(false);
  const [scan, A] = useState<any>(),
    [busy, B] = useState(""),
    [error, E] = useState(""),
    [progress, G] = useState([0, 0, 0]),
    [page, N] = useState(4);
  const [folder, F] = useState(""),
    [scope, H] = useState("files"),
    [query, Q] = useState(""),
    [ext, X] = useState(""),
    [min, M] = useState(""),
    [sort, T] = useState("Size"),
    [reverse, R] = useState(false),
    [offset, O] = useState(0),
    [list, L] = useState<any>({ rows: [] });
  const [dup, U] = useState<any>(),
    [selected, J] = useState<number[]>([]),
    [modal, V] = useState(false),
    [detail, I] = useState<any>();
  useEffect(() => {
    localStorage.setItem("workers", String(workers));
  }, [workers]);
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (
        detail ||
        modal ||
        settings ||
        details ||
        document.querySelector(".folded,.locations")
      )
        return;
      if (e.ctrlKey && e.key.toLowerCase() === "r") {
        e.preventDefault();
        if (!busy) run();
      }
      if (!scan || busy) return;
      if (e.ctrlKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        if (page !== 2) go(2);
        requestAnimationFrame(() =>
          document.querySelector<HTMLInputElement>(".filters input")?.focus(),
        );
      }
      if (
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLSelectElement
      )
        return;
      if (page === 0 && e.key === "Backspace" && list.parent) {
        e.preventDefault();
        open({ dir: true, path: list.parent });
      }
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
  const refresh = () =>
    call("drives")
      .then((d) => {
        D(d);
        P((p) => p || d[0]?.path || "");
      })
      .catch((e) => E(String(e)));
  useEffect(() => {
    call("drives")
      .then((ds) => {
        D(ds);
        const system = ds.find((d: any) => d.system);
        const preferred = localStorage.getItem("start");
        if (preferred) {
          P(preferred);
          call("location", { path: preferred })
            .then((p) => run(p))
            .catch((e) => E("Startup folder unavailable. " + String(e)));
        } else if (system) run(system.path);
        else P(ds[0]?.path || "");
      })
      .catch((e) => E(String(e)));
  }, []);
  useEffect(() => {
    if (busy !== "Scanning") return;
    const t = setInterval(() => call("progress").then((p) => p && G(p)), 300);
    return () => clearInterval(t);
  }, [busy]);
  useEffect(() => {
    const close = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        I(null);
        V(false);
        S(false);
        setDetails(false);
      }
    };
    window.addEventListener("keydown", close);
    return () => window.removeEventListener("keydown", close);
  }, []);
  const reset = () => {
    setApp("");
    Z("");
    Q("");
    X("");
    M("");
    O(0);
    T("Size");
    R(false);
  };
  const go = (n: number) => {
    if (n !== page) L({ rows: [] });
    reset();
    N(n);
    F(scan?.path || "");
    H(n === 1 ? "folder" : "files");
    J([]);
    E("");
  };
  async function run(p = path) {
    if (!p) return;
    if (busy === "Scanning" && scanning.current) {
      pending.current = p;
      await call("cancel");
      return;
    }
    if (busy && busy !== "Scanning") return;
    scanning.current = true;
    B("Scanning");
    E("");
    G([0, 0, 0]);
    P(p);
    A(undefined);
    U(undefined);
    L({ rows: [] });
    go(4);
    try {
      const a = await call("scan", { path: p, workers });
      A(a);
      F(p);
      refresh();
    } catch (e) {
      E(String(e));
    } finally {
      scanning.current = false;
      B("");
      if (pending.current) {
        const next = pending.current;
        pending.current = "";
        setTimeout(() => run(next), 0);
      }
    }
  }
  useEffect(() => {
    if (!scan || page >= 3) return;
    let stale = false;
    const t = setTimeout(
      () =>
        call("list", {
          path: folder,
          generation: scan.generation,
          scope: page === 0 ? "folder" : scope,
          query,
          app,
          ext,
          min: Math.round(+min * 1048576),
          max: max ? Math.round(+max * 1048576) : null,
          sort,
          reverse,
          offset,
        })
          .then((r) => {
            if (!stale) {
              L(r);
            }
          })
          .catch((e) => E(String(e))),
      query || ext || min || max ? 150 : 0,
    );
    return () => {
      stale = true;
      clearTimeout(t);
    };
  }, [
    scan,
    folder,
    page,
    query,
    app,
    ext,
    min,
    max,
    sort,
    reverse,
    offset,
    scope,
  ]);
  const open = (r: any) => {
    if (!r.dir) {
      I(r);
      return;
    }
    go(0);
    if (folder !== r.path) L({ rows: [] });
    F(r.path);
  };
  async function duplicate(pos = 0, first = true, all = false) {
    E("");
    B("Comparing files");
    J([]);
    try {
      U({
        ...(await call(first ? "duplicates" : "groups", {
          generation: scan.generation,
          offset: pos,
          all,
        })),
        pos,
        all,
      });
    } catch (e) {
      E(String(e));
    } finally {
      B("");
    }
  }
  const candidates = dup?.picks || [];
  const chosen = candidates.filter((r: any) => selected.includes(r.id));
  const bytes = chosen.reduce((n: number, r: any) => n + r.allocated, 0);
  async function recycle() {
    V(false);
    B("Revalidating copies");
    try {
      const v = await call("recycle", {
        generation: scan.generation,
        ids: selected,
      });
      A(undefined);
      U(undefined);
      J([]);
      E(
        v.moved +
          " moved to Recycle Bin · " +
          v.skipped +
          " skipped. Scan again for fresh totals.",
      );
      refresh();
    } catch (e) {
      E(String(e));
    } finally {
      B("");
    }
  }
  const choose = () =>
    call("folder")
      .then((p) => p && run(p))
      .catch((e) => E(String(e)));
  const disk = drives.find((d) => d.path === path);
  const pager = (
    pos: number,
    n: number,
    count: number,
    set: (n: number) => void,
  ) => (
    <div className="line">
      <small>
        {count ? pos + 1 : 0}–{Math.min(pos + n, count)} of{" "}
        {count?.toLocaleString("en-US")}
      </small>
      <span className="fill" />
      <button disabled={!pos} onClick={() => set(pos - n)}>
        Previous
      </button>
      <button disabled={pos + n >= count} onClick={() => set(pos + n)}>
        Next
      </button>
    </div>
  );
  return (
    <>
      <Panel
        {...{
          scan,
          progress,
          go,
          page,
          busy,
          path,
          disk,
          drives,
          run,
          choose,
          call,
          fmt,
          B,
          E,
          error,
          open,
        }}
        filter={(key: string, app: boolean) => {
          go(2);
          if (app) setApp(key);
          else X(key);
        }}
        dismiss={() => {
          S(false);
          setDetails(false);
          I(null);
          V(false);
        }}
        settings={() => S(true)}
        details={() => setDetails(true)}
        cancel={() => {
          pending.current = "";
          call("cancel");
        }}
        done={(v: any) => {
          A(undefined);
          U(undefined);
          J([]);
          refresh();
          E(
            v.moved +
              " moved to Recycle Bin · " +
              v.skipped +
              " skipped. Rescan for fresh totals.",
          );
        }}
      >
        {busy ? (
          <div className="empty">
            <div className="pulse" />
            <h2>{busy === "Scanning" ? fmt(progress[2]) : busy}</h2>
            <p>
              {busy === "Scanning"
                ? count(progress[0]) +
                  " files · " +
                  count(progress[1]) +
                  " folders"
                : busy === "Comparing files"
                  ? "Checking matching files locally"
                  : "Verifying selected files"}
            </p>
          </div>
        ) : !scan ? (
          <div className="empty">
            {drives.map((d) => (
              <button
                key={d.path}
                className="entry"
                onClick={() => run(d.path)}
              >
                <HardDrive />
                <span>
                  {d.path} · {fmt(d.free)} free
                </span>
                Scan drive <ArrowRight />
              </button>
            ))}
            <button onClick={choose}>
              <Folder />
              Choose folder
            </button>
          </div>
        ) : (
          <>
            {page === 0 ? (
              <MapView
                scan={scan}
                folder={folder}
                list={list}
                open={open}
                showFiles={() => {
                  go(1);
                  F(folder);
                }}
                filter={(k: string, isApp: boolean) => {
                  go(2);
                  if (isApp) setApp(k);
                  else X(k);
                }}
              />
            ) : page === 3 ? (
              <Cleaner
                reviews={scan.reviews}
                report={dup}
                selected={selected}
                select={J}
                review={() => V(true)}
                inspect={I}
                fmt={fmt}
                load={duplicate}
                pager={pager}
              />
            ) : (
              <>
                <div className="line">
                  {page === 1 ? (
                    <>
                      <button
                        disabled={!list.parent}
                        onClick={() => open({ dir: true, path: list.parent })}
                      >
                        <ArrowUp />
                      </button>
                      <span className="crumb">{folder}</span>
                    </>
                  ) : (
                    ["files", "dirs"].map((k) => (
                      <button
                        key={k}
                        className={scope === k ? "on" : ""}
                        onClick={() => {
                          reset();
                          H(k);
                        }}
                      >
                        {k === "dirs" ? "Largest folders" : "Largest files"}
                      </button>
                    ))
                  )}
                </div>
                <div className="line filters">
                  {app && (
                    <button
                      className="on"
                      onClick={() => {
                        setApp("");
                        O(0);
                      }}
                      title="Clear app filter"
                    >
                      {app} ×
                    </button>
                  )}
                  <Search />
                  <input
                    className="fill"
                    placeholder={
                      page === 1 ? "Filter this folder" : "Search all paths"
                    }
                    value={query}
                    onChange={(e) => {
                      Q(e.target.value);
                      O(0);
                    }}
                  />
                  <input
                    disabled={page === 2 && scope === "dirs"}
                    placeholder="Extension"
                    value={ext}
                    onChange={(e) => {
                      X(e.target.value);
                      O(0);
                    }}
                  />
                  <input
                    placeholder="Min MiB"
                    type="number"
                    min="0"
                    value={min}
                    onChange={(e) => {
                      M(e.target.value);
                      O(0);
                    }}
                  />
                  <input
                    placeholder="Max MiB"
                    type="number"
                    min="0"
                    value={max}
                    onChange={(e) => {
                      Z(e.target.value);
                      O(0);
                    }}
                  />
                  <select
                    value={sort}
                    onChange={(e) => {
                      T(e.target.value);
                      O(0);
                    }}
                  >
                    <option>Size</option>
                    <option>Name</option>
                    <option>Modified</option>
                  </select>
                  <button
                    title="Reverse order"
                    onClick={() => {
                      R(!reverse);
                      O(0);
                    }}
                  >
                    <ArrowUpDown />
                  </button>
                </div>
                {page === 1 &&
                  offset === 0 &&
                  sort === "Size" &&
                  !reverse &&
                  list.rows.some((r: any) => r.size) && (
                    <div className="mini">
                      <Tree rows={list.rows} open={open} />
                    </div>
                  )}
                {pager(offset, 100, list.count || 0, O)}
                {list.rows.map((r: any) => (
                  <button
                    className="row"
                    key={r.path}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      I(r);
                    }}
                    onClick={() => open(r)}
                  >
                    {r.dir ? <Folder /> : <File />}
                    <div className="fill">
                      {r.name}
                      {page === 2 && <small>{r.path}</small>}
                    </div>
                    {r.owner && (
                      <small className="owner" title={r.owner.reason}>
                        Likely · {r.owner.app}
                      </small>
                    )}
                    {r.modified > 0 && (
                      <small>
                        {new Date(r.modified * 1000).toLocaleDateString()}
                      </small>
                    )}
                    <b>{fmt(r.size)}</b>
                    <ChevronRight />
                  </button>
                ))}
              </>
            )}
          </>
        )}
      </Panel>
      {(settings || details) && (
        <div
          className="shade"
          onClick={() => {
            S(false);
            setDetails(false);
          }}
        >
          <section onClick={(e) => e.stopPropagation()}>
            {settings ? (
              <>
                <h2>Scan settings</h2>
                <p>Applies to your next scan.</p>
                <label>
                  Workers{" "}
                  <input
                    type="number"
                    min={1}
                    max={64}
                    value={workers}
                    onChange={(e) =>
                      W(Math.min(64, Math.max(1, Math.round(+e.target.value))))
                    }
                  />
                </label>
              </>
            ) : (
              scan && (
                <>
                  <h2>Scan details</h2>
                  <p>{scan.path}</p>
                  <p>
                    {fmt(scan.bytes)} logical size · {count(scan.ms)} ms scan
                    and merge
                  </p>
                  <p>
                    {scan.errors} access errors · {scan.links} links or reparse
                    points skipped
                  </p>
                  <p>
                    The map shows up to 12 large items here. Logical sizes can
                    differ from disk usage. The capacity bar shows drive usage
                    with approximate color shares.
                  </p>
                </>
              )
            )}
            <button
              className="primary"
              onClick={() => {
                S(false);
                setDetails(false);
              }}
            >
              Done
            </button>
          </section>
        </div>
      )}
      {detail && (
        <FileInfo
          generation={scan.generation}
          item={detail}
          close={() => I(null)}
          fmt={fmt}
        />
      )}
      {modal && (
        <div className="shade">
          <section>
            <h2>Review {chosen.length} copies</h2>
            <p>
              {fmt(bytes)} estimated allocated space. Recycled files still use
              space until you empty the bin. A matching copy stays in each
              group.
            </p>
            <div className="review">
              {chosen.map((r: any) => (
                <p key={r.id}>
                  Recycle · {r.path}
                  <br />
                  Keep · {r.keep.path}
                </p>
              ))}
            </div>
            <div className="line">
              <button onClick={() => V(false)}>Cancel</button>
              <button className="primary" onClick={recycle}>
                <Trash2 />
                Move to Recycle Bin
              </button>
            </div>
          </section>
        </div>
      )}
    </>
  );
}
createRoot(document.getElementById("root")!).render(<App />);

import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Copy, ShieldCheck, ChevronRight } from "lucide-react";

export type Item = {
  id: number;
  name: string;
  path: string;
  size: number;
  dir?: boolean;
  owner?: { app: string; reason: string };
};
type Pick = Item & { lower: boolean; keep: Item; allocated: number };
type Report = {
  count: number;
  linked: number;
  errors: number;
  all: boolean;
  pos: number;
  total: number;
  groups: Item[][];
  picks: Pick[];
};
type Format = (n: number) => string;
type Props = {
  reviews: {
    key: string;
    bytes: number;
    count: number;
    reason: string;
    sample: Item;
  }[];
  report?: Report;
  selected: number[];
  select: (ids: number[]) => void;
  review: () => void;
  inspect: (item: Item) => void;
  fmt: Format;
  load: (pos: number, first: boolean, all: boolean) => void;
  pager: (
    pos: number,
    n: number,
    count: number,
    change: (pos: number) => void,
  ) => React.ReactNode;
};

export function FileInfo({
  item,
  generation,
  close,
  fmt,
}: {
  item: Item;
  generation: number;
  close: () => void;
  fmt: Format;
}) {
  const [status, message] = useState("");
  const reveal = () =>
    invoke("request", {
      action: "reveal",
      args: { generation, path: item.path },
    })
      .then(() => message("Opened in Explorer"))
      .catch((e) => message(String(e)));
  const copy = () =>
    navigator.clipboard
      .writeText(item.path)
      .then(() => message("Path copied"))
      .catch(() => message("Clipboard unavailable"));
  const [opener, set] = useState<string | null>();
  useEffect(() => {
    if (item.dir) {
      set(null);
      return;
    }
    let stale = false;
    invoke<string | null>("request", {
      action: "opener",
      args: { path: item.path },
    })
      .then((v) => {
        if (!stale) set(v);
      })
      .catch(() => set(null));
    return () => {
      stale = true;
    };
  }, [item.path]);
  return (
    <div className="shade" onClick={close}>
      <section
        role="dialog"
        aria-modal="true"
        aria-label="File details"
        onClick={(e) => e.stopPropagation()}
      >
        <h2>{item.name}</h2>
        <p>
          {item.path}
          <br />
          {fmt(item.size)} logical size
        </p>
        <h3>Likely app · {item.owner?.app || "Unknown"}</h3>
        <p>
          {item.owner?.reason ||
            "No recognized app folder. This file may still be needed."}
        </p>
        {!item.dir && (
          <>
            <h3>
              Opens with ·{" "}
              {opener === undefined
                ? "Checking…"
                : opener || "No association found"}
            </h3>
            <p>
              The Windows file association only indicates how this file type
              opens. DiskLens does not track which processes use it.
            </p>
          </>
        )}
        <div role="status">{status}</div>
        <div className="line">
          <button onClick={reveal}>Show in Explorer</button>
          <button onClick={copy}>Copy path</button>
          <button autoFocus className="primary" onClick={close}>
            Close
          </button>
        </div>
      </section>
    </div>
  );
}

export function Cleaner({
  reviews,
  report: r,
  selected,
  select,
  review,
  inspect,
  fmt,
  load,
  pager,
}: Props) {
  const [goal, changeGoal] = useState("");
  if (!r)
    return (
      <section>
        <h3>Find duplicate copies</h3>
        <p>
          Compare file contents locally. Only supported copies in Downloads with
          an identical personal file can be recycled. Large drives may take a
          while.
        </p>
        <button className="primary" onClick={() => load(0, true, false)}>
          <Copy />
          Compare files
        </button>
        {!!reviews.length && (
          <div className="insights">
            <h3>Worth reviewing</h3>
            <small>
              Logical totals. Only eligible files appear in the Overview cleanup preview.
            </small>
            {reviews.map((g) => (
              <details key={g.key}>
                <summary>
                  {g.key} · {fmt(g.bytes)}
                </summary>
                <p>
                  {g.count.toLocaleString()} files. {g.reason}
                </p>
                <button className="row" onClick={() => inspect(g.sample)}>
                  <span className="fill">Largest · {g.sample.name}</span>
                  {fmt(g.sample.size)} <ChevronRight />
                </button>
              </details>
            ))}
          </div>
        )}
      </section>
    );
  const all = r.all || !r.total;
  const lower = r.picks.filter((p) => p.lower && p.allocated > 0);
  const target = +goal * 1024 ** 3;
  const plan = () => {
    let total = 0;
    const ids: number[] = [];
    for (const p of lower) {
      if (target > 0 && total >= target) break;
      ids.push(p.id);
      total += p.allocated;
    }
    select(ids);
  };
  const chosen = r.picks.filter((p) => selected.includes(p.id));
  const planned = chosen.reduce((n, p) => n + p.allocated, 0);
  return (
    <div className="cleaner">
      <div className="line">
        <button
          className={!all ? "on" : ""}
          disabled={!r.total}
          onClick={() => load(0, false, false)}
        >
          Suggestions · {r.total}
        </button>
        <button
          className={all ? "on" : ""}
          onClick={() => load(0, false, true)}
        >
          All groups · {r.count}
        </button>
        <span className="fill" />
        <small>
          {r.linked} linked entries excluded · {r.errors} read errors
        </small>
      </div>
      {!r.total && (
        <p>
          No eligible copies found. Files outside the cleanup rules stay
          protected.
        </p>
      )}
      {all ? (
        r.groups.map((g, i) => (
          <section key={i}>
            <h3>
              {fmt(g[0].size)} each · {g.length} matching files
            </h3>
            {g.map((f) => (
              <button key={f.id} className="row" onClick={() => inspect(f)}>
                <span className="fill">{f.path}</span>
                <small>{f.owner?.app || "Unknown app"}</small>
                <ChevronRight />
              </button>
            ))}
          </section>
        ))
      ) : (
        <>
          <p>
            Lower risk first, then largest allocated size. Check the retained
            file before choosing a copy.
          </p>
          <div className="line sticky">
            <input
              style={{ width: 128 }}
              type="number"
              value={goal}
              min="0.01"
              step="any"
              placeholder="Goal in GiB"
              aria-label="Storage goal in GiB"
              onChange={(e) => changeGoal(e.target.value)}
            />
            <button
              disabled={!lower.length || (!!goal && !(target > 0))}
              onClick={plan}
            >
              <ShieldCheck />
              {goal ? "Plan lower risk" : "Select lower risk"}
            </button>
            <button onClick={() => select([])}>Clear</button>
            <span className="fill" />
            <button
              className="primary"
              disabled={!chosen.length}
              onClick={review}
            >
              Review {chosen.length} ·{" "}
              {fmt(chosen.reduce((n, p) => n + p.allocated, 0))}
            </button>
          </div>
          <small>
            Plans use lower-risk copies on this page only, up to 30 per review.{" "}
            {target > 0 && planned < target
              ? fmt(target - planned) + " short of your goal."
              : target > 0
                ? "Estimated goal reached."
                : ""}
          </small>
          {r.picks.map((p) => (
            <section key={p.id}>
              <div className="line">
                <label>
                  <input
                    type="checkbox"
                    checked={selected.includes(p.id)}
                    onChange={() =>
                      select(
                        selected.includes(p.id)
                          ? selected.filter((id) => id !== p.id)
                          : [...selected, p.id],
                      )
                    }
                  />{" "}
                  {p.name}
                </label>
                <span className="fill" />
                <small>
                  {p.lower
                    ? "Lower risk · matching name"
                    : "Review · renamed or nested"}
                </small>
                <b>{fmt(p.allocated)}</b>
              </div>
              <button className="row" onClick={() => inspect(p)}>
                Copy <span className="fill">{p.path}</span>
                <ChevronRight />
              </button>
              <button className="row" onClick={() => inspect(p.keep)}>
                Keep <span className="fill">{p.keep.path}</span>
                <ChevronRight />
              </button>
            </section>
          ))}
        </>
      )}
      {pager(r.pos, 30, all ? r.count : r.total, (pos) =>
        load(pos, false, all),
      )}
    </div>
  );
}

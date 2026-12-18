import React, { useState } from "react";
import { Folder, ArrowRight, Star, X, HardDrive, Pin } from "lucide-react";
export function Locations({ call, path, drives, fmt, run, close }: any) {
  const [saved, S] = useState<string[]>(() =>
    JSON.parse(localStorage.getItem("saved") || "[]"),
  );
  const [start, D] = useState(localStorage.getItem("start") || "");
  const [input, I] = useState(""),
    [error, E] = useState(""),
    [pending, P] = useState(false);
  function save(paths: string[]) {
    S(paths);
    localStorage.setItem("saved", JSON.stringify(paths));
  }
  function startup(p: string) {
    D(p);
    localStorage.setItem("start", p);
  }
  async function submit(raw: string, pin = false) {
    if (pending) return;
    P(true);
    E("");
    try {
      const p = await call("location", { path: raw });
      if (pin) {
        save([p, ...saved.filter((x) => x.toLowerCase() !== p.toLowerCase())]);
        I("");
      } else {
        close();
        run(p);
      }
    } catch (e) {
      E(String(e));
    } finally {
      P(false);
    }
  }
  return (
    <div className="locations">
      <form
        onSubmit={(e) => {
          e.preventDefault();
          submit(input);
        }}
      >
        <input
          autoFocus
          className="fill"
          placeholder="Paste a local path, e.g. D:\Projects"
          aria-label="Folder or drive path"
          value={input}
          onChange={(e) => I(e.target.value)}
        />
        <button
          type="button"
          onClick={async () => {
            try {
              const p = await call("folder");
              if (p) I(p);
            } catch (e) {
              E(String(e));
            }
          }}
        >
          <Folder />
          Browse
        </button>
        <button
          type="button"
          disabled={pending || !(input.trim() || path)}
          onClick={() => submit(input.trim() || path, true)}
          title="Save entered path or current location"
        >
          <Pin />
          Save
        </button>
        <button className="primary-cta" disabled={pending || !input.trim()}>
          Scan
          <ArrowRight />
        </button>
      </form>
      {error && <p role="alert">{error}</p>}
      <div className="places">
        {drives.map((d: any) => (
          <div key={d.path}>
            <button
              className="fill"
              disabled={pending}
              onClick={() => submit(d.path)}
            >
              <HardDrive />
              {d.path} · {fmt(d.free)} free
            </button>
            <button
              title="Scan on startup"
              aria-pressed={start ? start === d.path : d.system}
              onClick={() => startup(d.system ? "" : d.path)}
            >
              <Star />
            </button>
          </div>
        ))}
        {saved.map((p) => (
          <div key={p}>
            <button
              className="fill"
              title={p}
              disabled={pending}
              onClick={() => submit(p)}
            >
              <Folder />
              <span>{p}</span>
            </button>
            <button
              title="Scan on startup"
              aria-pressed={start === p}
              onClick={() => startup(start === p ? "" : p)}
            >
              <Star />
            </button>
            <button
              title="Forget location"
              onClick={() => {
                if (start === p) startup("");
                save(saved.filter((x) => x !== p));
              }}
            >
              <X />
            </button>
          </div>
        ))}
      </div>
      <small>
        Save keeps a shortcut on this PC. Star a location to scan it at startup.
      </small>
    </div>
  );
}

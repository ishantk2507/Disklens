import React, { useEffect, useRef, useState, useLayoutEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChevronLeft, ChevronRight } from "lucide-react";

type Place = { x: number; y: number; edge: string; monitor?: string };
const home = { x: 0.5, y: 0, edge: "top" };
const pages = [4, 0, 2, 3];
const names = ["Overview", "Storage map", "Large files", "Duplicates"];
export const windowAction = (
  action: string,
  height = 0,
  compact = false,
  place: Place = home,
) => invoke<Place>("notch", { action, height, compact, place });

export function usePlacement(
  stage: React.RefObject<HTMLDivElement | null>,
  mini: boolean,
  error: (message: string) => void,
  ready: () => void,
) {
  const [place, set] = useState<Place>(
    () => JSON.parse(localStorage.getItem("placement") || "null") || home,
  );
  const dragging = useRef(false),
    moved = useRef(false);
  const queue = useRef(Promise.resolve());
  const schedule = (task: () => Promise<void>) => {
    queue.current = queue.current.then(task).catch((e) => error(String(e)));
  };
  const save = (p: Place) => {
    if (!p) return;
    localStorage.setItem("placement", JSON.stringify(p));
    set(p);
  };
  const height = () =>
    Math.ceil(stage.current?.getBoundingClientRect().height || 380);
  useLayoutEffect(() => {
    const node = stage.current!;
    let last = 0;
    let alive = true,
      revision = 0;
    const observer = new ResizeObserver(() => {
      const h = height();
      if (h === last || dragging.current) return;
      last = h;
      const id = ++revision;
      schedule(async () => {
        if (!alive || revision !== id) return;
        await windowAction("layout", h, mini, place);
        // Wait for WebView2 to paint the new viewport before revealing the panel.
        if (!mini)
          requestAnimationFrame(() =>
            requestAnimationFrame(() => {
              if (alive && id === revision && height() === h) ready();
            }),
          );
      });
    });
    observer.observe(node);
    return () => {
      alive = false;
      observer.disconnect();
    };
  }, [mini, place, ready]);
  const drag = (e: React.PointerEvent<HTMLElement>) => {
    if (e.button !== 0 || !e.isPrimary) return;
    const node = e.currentTarget;
    const box = stage.current!.getBoundingClientRect();
    const grab = {
      ...place,
      gx: (e.clientX - box.x) / box.width,
      gy: (e.clientY - box.y) / box.height,
    };
    const x = e.screenX,
      y = e.screenY;
    moved.current = false;
    node.setPointerCapture(e.pointerId);
    let pending = false;
    node.onpointermove = (v) => {
      if (!moved.current && Math.hypot(v.screenX - x, v.screenY - y) < 5)
        return;
      moved.current = dragging.current = true;
      if (pending) return;
      pending = true;
      schedule(async () => {
        try {
          await windowAction("move", height(), mini, grab);
        } finally {
          pending = false;
        }
      });
    };
    node.onlostpointercapture = () => {
      node.onpointermove = null;
      node.onlostpointercapture = null;
      if (!dragging.current) return;
      schedule(async () => {
        try {
          save(await windowAction("drop", height(), mini, grab));
        } finally {
          dragging.current = false;
        }
      });
    };
  };
  const side = place.edge === "left" || place.edge === "right";
  const w = side ? 38 : 336,
    h = side ? 336 : 38;
  const style = {
    "--nx": place.x,
    "--ny": place.y,
    "--nw": w + "px",
    "--nh": h + "px",
  } as React.CSSProperties;
  return { place, drag, moved, dragging, style, reset: () => save(home) };
}

export function Pager({ page, go, disabled, stage }: any) {
  const index = pages.indexOf(page === 1 ? 2 : page);
  const change = (dir: number) => {
    if (disabled || document.querySelector(".shade,.locations,.folded")) return;
    const next = (index + dir + pages.length) % pages.length;
    const shell = stage.current as HTMLElement;
    shell.style.setProperty("--slide", dir > 0 ? "32px" : "-32px");
    go(pages[next]);
  };
  const navigate = useRef(change);
  useLayoutEffect(() => {
    navigate.current = change;
  });
  useEffect(() => {
    const node = stage.current as HTMLElement;
    let startX = 0,
      startY = 0,
      pointer = -1,
      delta = 0,
      last = 0,
      used = false;
    const down = (e: PointerEvent) => {
      if (
        !e.isPrimary ||
        e.button !== 0 ||
        (e.target as HTMLElement).closest(
          "input,select,.drag,.locations,.compact,.paths",
        )
      )
        return;
      startX = e.clientX;
      startY = e.clientY;
      pointer = e.pointerId;
    };
    const up = (e: PointerEvent) => {
      if (pointer !== e.pointerId) return;
      pointer = -1;
      const dx = e.clientX - startX;
      if (
        Math.abs(dx) < 50 ||
        Math.abs(dx) < Math.abs(e.clientY - startY) * 1.6
      )
        return;
      const block = (ev: Event) => {
        ev.stopImmediatePropagation();
        ev.preventDefault();
      };
      node.addEventListener("click", block, { capture: true, once: true });
      setTimeout(() => node.removeEventListener("click", block, true), 300);
      navigate.current(dx < 0 ? 1 : -1);
    };
    const wheel = (e: WheelEvent) => {
      if (
        e.ctrlKey ||
        !e.deltaX ||
        Math.abs(e.deltaX) < Math.abs(e.deltaY) * 1.5
      )
        return;
      e.preventDefault();
      if (e.timeStamp - last > 240) {
        delta = 0;
        used = false;
      }
      last = e.timeStamp;
      delta += e.deltaX;
      if (!used && Math.abs(delta) > 55) {
        used = true;
        navigate.current(Math.sign(delta));
      }
    };
    const key = (e: KeyboardEvent) => {
      if (
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLSelectElement ||
        e.altKey ||
        e.ctrlKey
      )
        return;
      if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
        e.preventDefault();
        navigate.current(e.key === "ArrowLeft" ? -1 : 1);
      }
    };
    node.addEventListener("pointerdown", down);
    node.addEventListener("pointerup", up);
    node.addEventListener("wheel", wheel, { passive: false });
    window.addEventListener("keydown", key);
    return () => {
      node.removeEventListener("pointerdown", down);
      node.removeEventListener("pointerup", up);
      node.removeEventListener("wheel", wheel);
      window.removeEventListener("keydown", key);
    };
  }, [stage]);
  const label = (i: number) => names[(index + i + 4) % 4];
  return (
    <div className="pager" title="Swipe or use the arrow keys">
      <button
        aria-label={"Previous · " + label(-1)}
        title={label(-1)}
        disabled={disabled}
        onClick={() => change(-1)}
      >
        <ChevronLeft />
      </button>
      <div aria-live="polite">
        <strong key={index}>{names[index]}</strong>
        <div>
          {pages.map((p, i) => (
            <i className={i === index ? "current" : ""} key={p} />
          ))}
        </div>
      </div>
      <button
        aria-label={"Next · " + label(1)}
        title={label(1)}
        disabled={disabled}
        onClick={() => change(1)}
      >
        <ChevronRight />
      </button>
    </div>
  );
}

export function useNotchMotion(
  stage: React.RefObject<HTMLDivElement | null>,
  error: (s: string) => void,
  locked: boolean,
  dismiss: () => void,
) {
  const [phase, setPhase] = useState<
    "closed" | "preparing" | "open" | "closing"
  >("open");
  const mini = phase === "closed";
  const ready = React.useCallback(
    () => setPhase((p) => (p === "preparing" ? "open" : p)),
    [],
  );
  const dock = usePlacement(stage, mini, error, ready);
  const fold = React.useCallback(
    () => setPhase((p) => (p === "closed" ? p : "closing")),
    [],
  );
  const expand = React.useCallback(
    () => setPhase((p) => (p === "closed" ? "preparing" : "open")),
    [],
  );
  useEffect(() => {
    if (phase !== "closing") return;
    const finish = () => setPhase((p) => (p === "closing" ? "closed" : p));
    const node = stage.current!.querySelector(".notch-shell")!;
    const done = (e: Event) => {
      if (
        e.target === node &&
        (e as TransitionEvent).propertyName === "clip-path"
      )
        finish();
    };
    node.addEventListener("transitionend", done);
    const timer = setTimeout(
      finish,
      matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 320,
    );
    return () => {
      clearTimeout(timer);
      node.removeEventListener("transitionend", done);
    };
  }, [phase]);
  const latest = useRef({ locked, dismiss });
  useLayoutEffect(() => {
    latest.current = { locked, dismiss };
  });
  useEffect(() => {
    if (mini) return;
    let generation = 0;
    const focus = () => {
      generation++;
    };
    const blur = () => {
      const id = ++generation;
      const protectedState = () =>
        latest.current.locked ||
        dock.dragging.current ||
        document.body.hasAttribute("data-dialog");
      if (protectedState()) return;
      setTimeout(async () => {
        if (id !== generation || protectedState() || document.hasFocus())
          return;
        const outside = await invoke<boolean>("notch", {
          action: "canFold",
          height: 0,
          compact: false,
          place: home,
        }).catch(() => false);
        if (
          outside &&
          id === generation &&
          !protectedState() &&
          !document.hasFocus()
        ) {
          latest.current.dismiss();
          fold();
        }
      }, 65);
    };
    window.addEventListener("blur", blur);
    window.addEventListener("focus", focus);
    return () => {
      focus();
      window.removeEventListener("blur", blur);
      window.removeEventListener("focus", focus);
    };
  }, [mini, fold]);
  return { dock, phase, mini, fold, expand };
}

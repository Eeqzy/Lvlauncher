import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

interface HSV {
  h: number; // 0..360
  s: number; // 0..100
  v: number; // 0..100
}

function hexToHsv(hex: string): HSV {
  const clean = hex.replace("#", "");
  if (!/^[0-9a-f]{6}$/i.test(clean)) return { h: 23, s: 82, v: 85 };
  const r = parseInt(clean.slice(0, 2), 16) / 255;
  const g = parseInt(clean.slice(2, 4), 16) / 255;
  const b = parseInt(clean.slice(4, 6), 16) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  let h = 0;
  if (d !== 0) {
    if (max === r) h = ((g - b) / d + (g < b ? 6 : 0)) * 60;
    else if (max === g) h = ((b - r) / d + 2) * 60;
    else h = ((r - g) / d + 4) * 60;
  }
  const s = max === 0 ? 0 : (d / max) * 100;
  const v = max * 100;
  return { h, s, v };
}

function hsvToHex(h: number, s: number, v: number): string {
  const sn = Math.max(0, Math.min(100, s)) / 100;
  const vn = Math.max(0, Math.min(100, v)) / 100;
  const hn = ((h % 360) + 360) % 360;
  const c = vn * sn;
  const x = c * (1 - Math.abs(((hn / 60) % 2) - 1));
  const m = vn - c;
  let r = 0, g = 0, b = 0;
  if (hn < 60) [r, g, b] = [c, x, 0];
  else if (hn < 120) [r, g, b] = [x, c, 0];
  else if (hn < 180) [r, g, b] = [0, c, x];
  else if (hn < 240) [r, g, b] = [0, x, c];
  else if (hn < 300) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  const toHex = (n: number) =>
    Math.round((n + m) * 255)
      .toString(16)
      .padStart(2, "0")
      .toUpperCase();
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

const quickSwatches = [
  "#D96B27",
  "#E5484D",
  "#DF5275",
  "#9B79E9",
  "#38A9E5",
  "#28B986",
  "#E5A00D",
  "#6E7681",
] as const;

export function ColorPicker({
  value,
  onPreview,
  onCommit,
  children,
}: {
  value: string;
  onPreview: (hex: string) => void;
  onCommit: (hex: string) => void;
  children: React.ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const [hsv, setHsv] = useState<HSV>(() => hexToHsv(value));
  const [draftHex, setDraftHex] = useState(value.toUpperCase());
  const [pos, setPos] = useState<{ top: number; left: number; ready: boolean }>({
    top: 0,
    left: 0,
    ready: false,
  });

  const triggerRef = useRef<HTMLButtonElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const svRef = useRef<HTMLDivElement>(null);
  const hueRef = useRef<HTMLDivElement>(null);
  const rafRef = useRef<number | null>(null);
  const latestHexRef = useRef(value.toUpperCase());
  const draggingSvRef = useRef(false);
  const draggingHueRef = useRef(false);

  // Sync internal HSV only when popover opens or external value changes while not dragging
  useEffect(() => {
    if (!draggingSvRef.current && !draggingHueRef.current) {
      const upper = value.toUpperCase();
      setHsv(hexToHsv(upper));
      setDraftHex(upper);
      latestHexRef.current = upper;
    }
  }, [value, open]);

  useEffect(() => {
    return () => {
      if (rafRef.current !== null) cancelAnimationFrame(rafRef.current);
    };
  }, []);

  const schedulePreview = useCallback(
    (hex: string) => {
      latestHexRef.current = hex;
      if (rafRef.current !== null) return;
      rafRef.current = requestAnimationFrame(() => {
        rafRef.current = null;
        onPreview(latestHexRef.current);
      });
    },
    [onPreview]
  );

  const updatePos = useCallback(() => {
    const trigger = triggerRef.current;
    if (!trigger) return;
    const rect = trigger.getBoundingClientRect();
    const popW = 248;
    const popH = popoverRef.current?.offsetHeight ?? 276;
    const margin = 8;
    const left = Math.max(
      margin,
      Math.min(window.innerWidth - popW - margin, rect.right - popW)
    );
    const spaceBelow = window.innerHeight - rect.bottom;
    const top =
      spaceBelow >= popH + margin
        ? rect.bottom + 6
        : Math.max(margin, rect.top - popH - 6);
    setPos({ top, left, ready: true });
  }, []);

  useLayoutEffect(() => {
    if (!open) return;
    updatePos();
    const handleResize = () => updatePos();
    window.addEventListener("resize", handleResize);
    window.addEventListener("scroll", handleResize, true);
    return () => {
      window.removeEventListener("resize", handleResize);
      window.removeEventListener("scroll", handleResize, true);
    };
  }, [open, updatePos]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        popoverRef.current?.contains(target) ||
        triggerRef.current?.contains(target)
      ) {
        return;
      }
      setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const applySvFromClient = useCallback(
    (clientX: number, clientY: number) => {
      const el = svRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      const s = Math.max(0, Math.min(100, ((clientX - rect.left) / rect.width) * 100));
      const v = Math.max(0, Math.min(100, (1 - (clientY - rect.top) / rect.height) * 100));
      setHsv(prev => {
        const next = { h: prev.h, s, v };
        const hex = hsvToHex(next.h, next.s, next.v);
        setDraftHex(hex);
        schedulePreview(hex);
        return next;
      });
    },
    [schedulePreview]
  );

  const applyHueFromClient = useCallback(
    (clientX: number) => {
      const el = hueRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      const h = Math.max(0, Math.min(360, ((clientX - rect.left) / rect.width) * 360));
      setHsv(prev => {
        const next = { h, s: prev.s, v: prev.v };
        const hex = hsvToHex(next.h, next.s, next.v);
        setDraftHex(hex);
        schedulePreview(hex);
        return next;
      });
    },
    [schedulePreview]
  );

  const finishDrag = useCallback(() => {
    if (draggingSvRef.current || draggingHueRef.current) {
      draggingSvRef.current = false;
      draggingHueRef.current = false;
      onCommit(latestHexRef.current);
    }
  }, [onCommit]);

  const pureHueHex = hsvToHex(hsv.h, 100, 100);
  const currentHex = hsvToHex(hsv.h, hsv.s, hsv.v);
  const validDraft = /^#[0-9a-f]{6}$/i.test(draftHex.trim());

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        aria-label="Выбрать собственный цвет"
        aria-expanded={open}
        aria-haspopup="dialog"
        onClick={() => setOpen(o => !o)}
        className="grid size-10 place-items-center rounded-lg hover:bg-hover focus-visible:outline-2 focus-visible:outline-warm"
      >
        {children}
      </button>

      {open &&
        createPortal(
          <div
            ref={popoverRef}
            role="dialog"
            aria-label="Пользовательский цвет акцента"
            className="fixed z-50 w-[248px] select-none rounded-xl border border-popover-edge bg-popover p-3 text-ink shadow-[0_12px_32px_#00000060] animate-[popover-up_120ms_ease-out]"
            style={{
              top: pos.top,
              left: pos.left,
              visibility: pos.ready ? "visible" : "hidden",
            }}
          >
            {/* Saturation / Value area */}
            <div
              ref={svRef}
              onPointerDown={e => {
                e.currentTarget.setPointerCapture(e.pointerId);
                draggingSvRef.current = true;
                applySvFromClient(e.clientX, e.clientY);
              }}
              onPointerMove={e => {
                if (!draggingSvRef.current) return;
                applySvFromClient(e.clientX, e.clientY);
              }}
              onPointerUp={finishDrag}
              onPointerCancel={finishDrag}
              className="relative h-[138px] w-full cursor-crosshair overflow-hidden rounded-[9px] border border-edge"
              style={{
                backgroundColor: pureHueHex,
                backgroundImage:
                  "linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, transparent)",
                touchAction: "none",
              }}
            >
              <span
                className="pointer-events-none absolute size-4 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow-[0_1px_4px_#000000aa]"
                style={{
                  left: `${hsv.s}%`,
                  top: `${100 - hsv.v}%`,
                  backgroundColor: currentHex,
                }}
              />
            </div>

            {/* Hue slider */}
            <div
              ref={hueRef}
              onPointerDown={e => {
                e.currentTarget.setPointerCapture(e.pointerId);
                draggingHueRef.current = true;
                applyHueFromClient(e.clientX);
              }}
              onPointerMove={e => {
                if (!draggingHueRef.current) return;
                applyHueFromClient(e.clientX);
              }}
              onPointerUp={finishDrag}
              onPointerCancel={finishDrag}
              className="relative mt-3 h-3.5 w-full cursor-pointer rounded-full border border-edge"
              style={{
                background:
                  "linear-gradient(to right, #f00 0%, #ff0 17%, #0f0 33%, #0ff 50%, #00f 67%, #f0f 83%, #f00 100%)",
                touchAction: "none",
              }}
            >
              <span
                className="pointer-events-none absolute top-1/2 size-4 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow-[0_1px_4px_#000000aa]"
                style={{
                  left: `${(hsv.h / 360) * 100}%`,
                  backgroundColor: pureHueHex,
                }}
              />
            </div>

            {/* Quick swatches */}
            <div className="mt-3 flex items-center justify-between gap-1">
              {quickSwatches.map(hex => (
                <button
                  key={hex}
                  type="button"
                  aria-label={`Цвет ${hex}`}
                  onClick={() => {
                    setHsv(hexToHsv(hex));
                    setDraftHex(hex);
                    latestHexRef.current = hex;
                    onPreview(hex);
                    onCommit(hex);
                  }}
                  className={`size-6 rounded-full border border-slider transition-transform hover:scale-110 ${
                    currentHex === hex ? "ring-2 ring-warm ring-offset-1 ring-offset-popover" : ""
                  }`}
                  style={{ backgroundColor: hex }}
                />
              ))}
            </div>

            {/* Preview + HEX + Done */}
            <div className="mt-3 flex items-center gap-2">
              <span
                className="size-8 shrink-0 rounded-[8px] border border-edge"
                style={{ backgroundColor: currentHex }}
              />
              <input
                aria-label="HEX код в палитре"
                aria-invalid={!validDraft}
                maxLength={7}
                spellCheck={false}
                value={draftHex}
                onChange={e => {
                  const raw = e.target.value;
                  setDraftHex(raw);
                  const normalized = raw.startsWith("#") ? raw : `#${raw}`;
                  if (/^#[0-9a-f]{6}$/i.test(normalized)) {
                    const upper = normalized.toUpperCase();
                    setHsv(hexToHsv(upper));
                    latestHexRef.current = upper;
                    onPreview(upper);
                    onCommit(upper);
                  }
                }}
                onBlur={() => {
                  if (!validDraft) setDraftHex(currentHex);
                }}
                className="h-8 min-w-0 flex-1 rounded-[8px] border border-edge bg-carbon px-2 font-mono text-xs uppercase text-ink"
              />
              <button
                type="button"
                onClick={() => {
                  onCommit(latestHexRef.current);
                  setOpen(false);
                }}
                className="h-8 shrink-0 rounded-[8px] bg-accent px-2.5 text-xs font-bold text-on-accent hover:opacity-90"
              >
                Готово
              </button>
            </div>
          </div>,
          document.body
        )}
    </>
  );
}

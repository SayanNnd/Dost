"use client";

import * as React from "react";
import { mount } from "@/lib/fabricui/mount";
import { Zipper as ZipperEngine } from "@/lib/fabricui/zipper-engine";
import "./zipper.css";

const useIsoLayoutEffect = typeof window !== "undefined" ? React.useLayoutEffect : React.useEffect;

export type ZipperProps = Omit<React.HTMLAttributes<HTMLDivElement>, "onChange"> & {
  /** Open or zipped (controlled). Changing it runs the zip open or shut. */
  open?: boolean;
  /** Start open (uncontrolled). */
  defaultOpen?: boolean;
  /** Called when it's unzipped all the way (true), and when it's zipped shut again by `open` going false (false). */
  onOpenChange?: (open: boolean) => void;
  /** A tick per tooth and a clack at the end, made in the browser. Default true. */
  sound?: boolean;
  /** A buzz on phones that can (Android). Default true. */
  haptics?: boolean;
  /** What screen readers call the pull. Default "Unzip". */
  label?: string;
};

export type ZipperHandle = { open: () => void; close: () => void };

/**
 * Zipper. Two flaps of cloth zipped shut over its children. Drag the pull
 * down: the teeth part one by one, the flaps peel back, the pull swings on
 * its hinge after your finger. Past halfway it runs on to the bottom by
 * itself; there the halves part with a clack and slide away.
 */
export const Zipper = React.forwardRef<ZipperHandle, ZipperProps>(function Zipper(
  { open, defaultOpen = false, onOpenChange, sound = true, haptics = true, label = "Unzip", className, children, ...props },
  ref,
) {
  const el = React.useRef<HTMLDivElement>(null);
  const engine = React.useRef<ZipperEngine | null>(null);
  const cb = React.useRef(onOpenChange);
  const start = React.useRef(open ?? defaultOpen);
  useIsoLayoutEffect(() => { cb.current = onOpenChange; });

  useIsoLayoutEffect(() => {
    const m = mount(() => new ZipperEngine(el.current!, { open: start.current, sound, haptics, onOpenChange: v => cb.current?.(v) }));
    engine.current = m.instance;
    return () => { m.dispose(); engine.current = null; };
  }, []);

  useIsoLayoutEffect(() => { engine.current?.set({ sound, haptics }); }, [sound, haptics]);

  // controlled: run it to the state it's given
  React.useEffect(() => {
    const e = engine.current;
    if (!e || open === undefined) return;
    if (open) e.open(); else e.close();
  }, [open]);

  React.useImperativeHandle(ref, () => ({ open: () => engine.current?.open(), close: () => engine.current?.close() }), []);

  return (
    <div ref={el} className={["fui fui-zipper zip", className].filter(Boolean).join(" ")} data-open={start.current ? "" : undefined} {...props}>
      <div className="zip__content">{children}</div>
      <div className="zip__flap" aria-hidden="true" />
      <div className="zip__flap" aria-hidden="true" />
      <canvas className="zip__canvas" aria-hidden="true" />
      <canvas className="zip__canvas" aria-hidden="true" />
      <canvas className="zip__canvas" aria-hidden="true" />
      <button
        type="button"
        className="zip__pull"
        role="slider"
        aria-label={label}
        aria-orientation="vertical"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={start.current ? 100 : 0}
      />
    </div>
  );
});

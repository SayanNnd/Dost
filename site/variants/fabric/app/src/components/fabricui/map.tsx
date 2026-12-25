"use client";

import * as React from "react";
import { mount } from "@/lib/fabricui/mount";
import { FoldMap as FoldMapEngine } from "@/lib/fabricui/map-engine";
import "./map.css";

const useIsoLayoutEffect = typeof window !== "undefined" ? React.useLayoutEffect : React.useEffect;

/** A place on the map, in the sheet's own px (north up). Dost: its id picks its sign, and the note has a language. */
export type MapPlace = {
  id: string;
  name: string;
  /** What waits there, on its card ("The mail to Asha"). */
  kind: string;
  x: number;
  y: number;
  /** The sentence for its card. */
  note: string;
  /** The language of the note, for its `lang` attribute. */
  lang?: string;
  /** Put the name on the left of its dot. */
  side?: "left";
};

export type FoldMapHandle = {
  /** Unfold it. */
  open: () => Promise<void>;
  /** Fold it back up. */
  close: () => Promise<void>;
  /** Send the pin to a place (the map must be open). */
  go: (id: string) => void;
  readonly isOpen: boolean;
};

export type FoldMapProps = Omit<React.HTMLAttributes<HTMLDivElement>, "children" | "title"> & {
  /** The places, each with a dot, a name and a card. The first is home: where the pin starts and distances are from. */
  places?: MapPlace[];
  /** The walk: place ids in order, drawn as a dashed line through them. */
  trail?: string[];
  /** The map's name, printed on it and on its cover. */
  title?: string;
  /** The sheet's size in px. Default 600 × 400. */
  width?: number;
  height?: number;
  /** Called with the id of the place whose card shows. */
  onPlaceChange?: (id: string) => void;
  /** Open (controlled). Leave out and it opens when the packet is clicked, folds when you call close(). */
  open?: boolean;
  /** Called as it starts to unfold (true) or fold up (false). */
  onOpenChange?: (open: boolean) => void;
  /** Called once it lies folded, ready to be opened. */
  onReady?: () => void;
};

/**
 * Fold map: a map of a made-up town printed on one soft sheet of cloth, folded
 * like a walking map. Click the packet and it opens a fold at a time; take
 * hold of the open sheet and it follows your hand. The pin is a drop you
 * drag (or hop with the arrow keys): it lands on a place with a squash, and
 * the place's card pops out above it as cloth.
 */
export const FoldMap = React.forwardRef<FoldMapHandle, FoldMapProps>(function FoldMap(
  { places, trail, title, width = 600, height = 400, open, onOpenChange, onPlaceChange, onReady, className, ...props },
  ref,
) {
  const el = React.useRef<HTMLDivElement>(null);
  const engine = React.useRef<FoldMapEngine | null>(null);
  const cbs = React.useRef({ onOpenChange, onPlaceChange, onReady, open });
  useIsoLayoutEffect(() => { cbs.current = { onOpenChange, onPlaceChange, onReady, open }; });
  // keyed on what they hold, not their identity: inline arrays don't rebuild it (and fold it back up)
  const placesJson = places && JSON.stringify(places);
  const trailJson = trail && JSON.stringify(trail);

  // controlled: show the prop
  const sync = React.useCallback(() => {
    const e = engine.current, o = cbs.current.open;
    if (!e || o === undefined) return;
    if (o) e.open(); else e.close();
  }, []);

  useIsoLayoutEffect(() => {
    let live = true, back = 0;
    const m = mount(() => new FoldMapEngine(el.current!, {
      ...(placesJson && { places: JSON.parse(placesJson) }),
      ...(trailJson && { trail: JSON.parse(trailJson) }),
      ...(title && { title }),
      width,
      height,
      onPlace: (id: string) => cbs.current.onPlaceChange?.(id),
      onChange: (o: boolean) => {
        const want = cbs.current.open;
        if (want === o) return;   // following the prop: the parent knows
        cbs.current.onOpenChange?.(o);
        // controlled, and the parent kept its value: back to it
        if (want !== undefined) { clearTimeout(back); back = window.setTimeout(() => { if (live) sync(); }, 0); }
      },
    }));
    engine.current = m.instance;
    sync();   // (rebuilt while open: open again)
    m.instance.ready.then(() => { if (live) cbs.current.onReady?.(); });
    return () => { live = false; clearTimeout(back); m.dispose(); engine.current = null; };
  }, [placesJson, trailJson, title, width, height, sync]);

  // controlled: follow the prop
  React.useEffect(() => { sync(); }, [open, sync]);

  React.useImperativeHandle(ref, () => ({
    open: () => engine.current?.open() ?? Promise.resolve(),
    close: () => engine.current?.close() ?? Promise.resolve(),
    go: (id: string) => engine.current?.go(id),
    get isOpen() { return engine.current?.isOpen ?? false; },
  }), []);

  // Dost: the sheet takes the page's theme, and its colours come from the page (--map-* in dost.css)
  return <div ref={el} className={["fui fui-map fmap", className].filter(Boolean).join(" ")} {...props} />;
});

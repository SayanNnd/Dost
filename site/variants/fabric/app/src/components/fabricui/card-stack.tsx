"use client";

import * as React from "react";
import { mount } from "@/lib/fabricui/mount";
import { CardStack as CardStackEngine } from "@/lib/fabricui/card-stack-engine";
import "./card-stack.css";

const useIsoLayoutEffect = typeof window !== "undefined" ? React.useLayoutEffect : React.useEffect;

export type CardStackProps = Omit<React.HTMLAttributes<HTMLDivElement>, "onChange"> & {
  /** The card on top at the start. Default 0. */
  defaultIndex?: number;
  /** Called with the index of the card that's come to the top. */
  onIndexChange?: (index: number) => void;
  /** What screen readers call the deck. Default "Cards". */
  label?: string;
};

export type CardStackHandle = { next: () => void; prev: () => void };

/**
 * Card stack. Each child is a card, and each card is a sheet of fabric. Take
 * hold of the top one and drag: it lifts where you hold it and the cloth
 * trails after. Flick it and it's thrown off, flapping, and goes to the back;
 * let go gently and it lies back down. Arrow keys, or next() and prev().
 */
export const CardStack = React.forwardRef<CardStackHandle, CardStackProps>(function CardStack(
  { defaultIndex = 0, onIndexChange, label = "Cards", className, children, ...props },
  ref,
) {
  const el = React.useRef<HTMLDivElement>(null);
  const engine = React.useRef<CardStackEngine | null>(null);
  const cb = React.useRef(onIndexChange);
  const start = React.useRef(defaultIndex);
  const cards = React.Children.toArray(children);
  const n = cards.length;
  useIsoLayoutEffect(() => { cb.current = onIndexChange; });

  useIsoLayoutEffect(() => {
    const m = mount(() => new CardStackEngine(el.current!, { index: start.current, onIndexChange: (i: number) => { start.current = i; cb.current?.(i); } }));
    engine.current = m.instance;
    return () => { m.dispose(); engine.current = null; };
  }, [n]);

  React.useImperativeHandle(ref, () => ({ next: () => engine.current?.next(), prev: () => engine.current?.prev() }), []);

  return (
    <div
      ref={el}
      className={["fui fui-card-stack cst", className].filter(Boolean).join(" ")}
      role="region"
      aria-roledescription="carousel"
      aria-label={label}
      tabIndex={0}
      // dragging a card isn't a swipe for anything it sits in (a carousel of its own, say)
      data-no-swipe=""
      {...props}
    >
      {cards.map((c, i) => (
        <div key={React.isValidElement(c) && c.key != null ? c.key : i} className="cst__card" role="group" aria-roledescription="slide" aria-label={`${i + 1} of ${n}`}>
          {c}
        </div>
      ))}
      <canvas className="cst__canvas" aria-hidden="true" />
    </div>
  );
});

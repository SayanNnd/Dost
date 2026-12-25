export class Zipper {
    static PAD: number;
    static END: number;
    static PITCH: number;
    static TAB: number;
    static HINGE: number;
    /** Zipping it up from s on its own, at a hand's pace (the cloth keeps up with the slider). */
    static "__#private@#zipUp"(s: any): {
        to: number;
        mode: string;
        from: any;
        t: number;
        dur: number;
        v: number;
    };
    static "__#private@#at"(e: any, y: any): any[];
    /**
     * @param {HTMLElement} root  the .zip element (holds .zip__content, the canvases and .zip__pull)
     * @param {{ onOpenChange?: (open: boolean) => void, sound?: boolean, haptics?: boolean, open?: boolean }} [options]
     */
    constructor(root: HTMLElement, { onOpenChange, sound, haptics, open }?: {
        onOpenChange?: (open: boolean) => void;
        sound?: boolean;
        haptics?: boolean;
        open?: boolean;
    });
    root: HTMLElement;
    onOpenChange: (open: boolean) => void;
    sound: boolean;
    haptics: boolean;
    content: Element;
    pull: Element;
    ov: Element;
    g2: any;
    sheets: ClothSheet[];
    gl: boolean;
    reduce: MediaQueryList;
    audio: ZipSound;
    state: string;
    s: number;
    vs: number;
    anim: {
        to: number;
        mode: string;
        from: any;
        t: number;
        dur: number;
        v: number;
    } | {
        to: number;
        mode: string;
        v: number;
    } | {
        v: number;
        to: number;
        mode: string;
    } | {
        to: number;
        mode: string;
        v: number;
    } | {
        to: number;
        mode: string;
        v: number;
    };
    drag: {
        id: any;
        off: number;
        x: number;
        y: number;
    };
    th: number;
    om: number;
    press: number;
    out: number;
    outT: number;
    teeth: number;
    quiet: number;
    raf: number;
    frame(now: any): void;
    pinDt: number;
    ro: ResizeObserver;
    mo: MutationObserver;
    /** Zip it open (runs the slider to the bottom, then the flaps slide away). */
    open(): void;
    /** Zip it shut: the flaps come back and the slider runs up to the top. */
    close(): void;
    out0: number;
    set({ sound, haptics }?: {}): void;
    destroy(): void;
    W: number;
    H: number;
    cx: number;
    y0: number;
    y1: number;
    dpr: number;
    pinSnap: boolean;
    col: {
        tooth: string;
        toothLo: string;
        tape: string;
        stitch: string;
        metalHi: string;
        metalLo: string;
        metalEdge: string;
        shade: string;
    };
    last: any;
    #private;
}
import { ClothSheet } from "./cloth-sheet";
/** A little synthesized sound: a tick per tooth (a fast run of them is the zip), a clack at the end. */
declare class ZipSound {
    ctx: any;
    last: number;
    out: any;
    noise: any;
    /** Called from a pointer or key press: browsers only let sound start from one. */
    wake(): void;
    /** `n` teeth parted over the last `span` seconds, at `speed` (px/s): spread over that time, so a fast pull buzzes. */
    ticks(n: any, span: any, speed: any): void;
    /** The end stop: a low knock and a bright click. */
    clack(strength?: number): void;
    close(): void;
    #private;
}
export {};

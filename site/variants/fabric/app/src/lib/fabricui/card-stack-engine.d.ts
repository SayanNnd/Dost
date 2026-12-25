export class CardStack {
    static PEEK: number;
    static SHRINK: number;
    static SHOW: number;
    static HZ: number;
    static F: number;
    static PAD: number;
    static LIFT: number;
    static FLING: number;
    static FAR: number;
    static DITHER: number;
    /**
     * @param {HTMLElement} root
     * @param {{ onIndexChange?: (index: number) => void, index?: number }} [options]
     */
    constructor(root: HTMLElement, { onIndexChange, index }?: {
        onIndexChange?: (index: number) => void;
        index?: number;
    });
    root: HTMLElement;
    onIndexChange: (index: number) => void;
    cards: Element[];
    canvas: Element;
    order: number[];
    sheets: any[];
    domT: Set<any>;
    tex: Map<any, any>;
    reduce: MediaQueryList;
    raf: number;
    frame(now: any): void;
    drag: {
        id: any;
        x0: any;
        y0: any;
        card: Element;
        lifted: boolean;
        pts: any[][];
    };
    swallow: boolean;
    warmT: NodeJS.Timeout;
    get index(): number;
    /** Throw the top card off (to the left, or the way `dir` says) and bring the next one up. */
    next(dir?: number): void;
    /** The card at the back flies in over the deck and lands on top. */
    prev(dir?: number): void;
    destroy(): void;
    dead: boolean;
    last: any;
    acc: number;
    gl: any;
    prog: any;
    loc: {
        aP: any;
        aN: any;
        aUV: any;
        uCanvas: any;
        uPad: any;
        uUV: any;
        uCell: any;
        uTex: any;
        uAlpha: any;
        uFold: any;
    };
    count: number;
    idxBuf: any;
    uvBuf: any;
    bP: Float32Array<ArrayBuffer>;
    bN: Float32Array<ArrayBuffer>;
    pBuf: any;
    nBuf: any;
    rect: DOMRect;
    CW: number;
    CH: number;
    dpr: number;
    fold: number;
    snapX: any;
    snapY: number;
    #private;
}

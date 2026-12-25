// Dost: written again for the made-up town. The engine has a size of its own, signs for the places, and go(id).
import { ClothDrop } from "./cloth-drop";

export type FoldMapPlace = {
    id: string;
    name: string;
    kind: string;
    x: number;
    y: number;
    note: string;
    lang?: string;
    side?: string;
};

export class FoldMap {
    static METRE: number;
    static SIGNS: Record<string, string[]>;
    static PIN: {
        drag: { w: number; z: number };
        glide: { w: number; z: number };
        lift: number;
        g: number;
        squash: { w: number; z: number };
        lean: { w: number; z: number };
    };
    static threads: string[];
    static weave(g: any, W: any, H: any, x?: number, y?: number, w?: any, h?: any): void;
    /** The made-up town as a picture in one ink (a data URL). */
    static town(W: number, H: number, places: FoldMapPlace[], ink?: string, accent?: string): string;
    constructor(root: HTMLElement, options?: {
        places?: FoldMapPlace[];
        trail?: string[];
        title?: string;
        width?: number;
        height?: number;
        onChange?: (open: boolean) => void;
        onPlace?: (id: string) => void;
    });
    root: HTMLElement;
    places: FoldMapPlace[];
    trail: FoldMapPlace[];
    title: string;
    W: number;
    H: number;
    onChange?: (open: boolean) => void;
    onPlace?: (id: string) => void;
    reduce: MediaQueryList;
    veil: ClothDrop;
    ready: Promise<void>;
    get isOpen(): boolean;
    wantOpen: boolean;
    /** Send the pin to a place. */
    go(id: string): void;
    /**
     * Stop everything it has running (the pin, the cloth's frames and timers)
     * and let its two WebGL contexts go. The component calls it on unmount.
     */
    destroy(): void;
    destroyed: boolean;
    /** Unfold it. With `focus`, the pin takes the focus. */
    open(focus?: boolean): Promise<void>;
    /** Fold it back up. */
    close(): Promise<void>;
}

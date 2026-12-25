export function createIdCard(stage: HTMLElement, opts?: {
    root?: HTMLElement;
    text?: Partial<typeof CARD_TEXT>;
    zoom?: boolean;
    entrance?: boolean;
    autoplay?: boolean;
    onReady?: () => void;
}): {
    setText: (next: any) => void;
    setZoom: (v: any) => void;
    destroy: () => void;
    readonly ready: boolean;
};
export { CARD_TEXT };
import { CARD_TEXT } from './id-card-textures';

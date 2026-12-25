export class Tabs {
    /**
     * @param {HTMLElement} root  the .tabs
     * @param {{ start?: number, onChange?: (i: number) => void }} [options]
     */
    constructor(root: HTMLElement, { start, onChange }?: {
        start?: number;
        onChange?: (i: number) => void;
    });
    onChange: (i: number) => void;
    list: Element;
    indicator: Element;
    slide: GooSlide;
    tabs: Element[];
    panels: any[];
    i: number;
    /**
     * @param {number} i
     * @param {boolean} [user]  from a click or a key (onChange is told)
     */
    select(i: number, user?: boolean): void;
    #private;
}
import { GooSlide } from "./goo-slide";

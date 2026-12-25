export const CARD_W: 5.4;
export const CARD_H: 8.56;
export class FabricSim {
    CX: any;
    CY: number;
    cardTop: number;
    SC: any;
    SR: any;
    strapDy: number;
    sx0: any;
    N: number;
    cardN: number;
    p: Float32Array<ArrayBuffer>;
    o: Float32Array<ArrayBuffer>;
    w: Float32Array<ArrayBuffer>;
    cardIdx: (r: any, c: any) => any;
    strapIdx: (r: any, c: any) => any;
    anchors: {
        id: any;
        x: number;
        y: number;
        z: number;
    }[];
    cA: Int32Array<ArrayBuffer>;
    cB: Int32Array<ArrayBuffer>;
    cK: Float32Array<ArrayBuffer>;
    cR: Float32Array<ArrayBuffer>;
    tA: Int32Array<ArrayBuffer>;
    tB: Int32Array<ArrayBuffer>;
    tR: Float32Array<ArrayBuffer>;
    rest: Float32Array<ArrayBuffer>;
    gravity: number;
    damping: number;
    swingDamping: number;
    iterations: number;
    shapeK: number;
    shapeScale: number;
    faceRate: number;
    faceMaxSpeed: number;
    breath: number;
    offsetY: number;
    time: number;
    windForce: number[];
    normals: any;
    grab: {
        ids: number[];
        wts: number[];
        wt: Float32Array<ArrayBuffer>;
        center: number;
        rx: number;
        ry: number;
        sx: any;
        sy: any;
        sz: any;
        tx: any;
        ty: any;
        tz: any;
        dx: number;
        dy: number;
        dz: number;
        maxL: number;
    };
    brush: {
        x: number;
        y: number;
        z: number;
        vx: number;
        vy: number;
        amt: number;
    };
    frame: {
        cx: number;
        cy: number;
        cz: number;
        ux: number;
        uy: number;
        uz: number;
        vx: number;
        vy: number;
        vz: number;
    };
    spinTarget: number;
    frameAccel: number;
    flutterSoft: number;
    gustWave: number;
    flutter: number;
    dist(a: any, b: any): number;
    /** Rigidly move the whole sheet (used for the entrance). */
    translateY(dy: any): void;
    /** Rotate the whole sheet about the vertical axis (entrance twist). */
    /** A push about the vertical axis (w rad/s, over one step dt): the card swings round, then eases back to face you. */
    nudgeSpin(w: any, dt: any): void;
    yaw(a: any): void;
    /** Best-fit rigid frame of the card (centre + in-plane axes). */
    computeFrame(): {
        cx: number;
        cy: number;
        cz: number;
        ux: number;
        uy: number;
        uz: number;
        vx: number;
        vy: number;
        vz: number;
    };
    shapeMatch(k: any, dt: any, soft?: number): void;
    step(dt: any): void;
    /** Hover: the pointer brushes the fabric like a breath of air. */
    stroke(x: any, y: any, z: any, vx: any, vy: any): void;
    /** Pinch a soft patch of fabric around the hit point. */
    startGrab(x: any, y: any, z: any): boolean;
    moveGrab(x: any, y: any, z: any): void;
    endGrab(): void;
}

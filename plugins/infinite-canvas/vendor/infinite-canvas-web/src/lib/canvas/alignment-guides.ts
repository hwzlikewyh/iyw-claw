import type { CanvasNodeData } from "@/types/canvas";

// 沿用上游 1.1.0 的吸附规则。阈值以屏幕像素计，辅助线和节点使用世界坐标。
type Point = { x: number; y: number };
type Positions = ReadonlyMap<string, Point>;
type Axis = keyof Point;
type Range = [number, number, number];
type Box = Record<Axis, Range>;
type Drag = { dx: number; dy: number; scale: number; disabled: boolean };
export type AlignmentGuide = { axis: Axis; position: number; start: number; end: number };

const SNAP_SCREEN_PX = 6;
const GUIDE_OVERSHOOT_PX = 14;
const MIN_SCALE = 0.25;
const EPSILON = 0.01;

function bounds(low: number, high: number): Range {
    return [low, (low + high) / 2, high];
}

function boxesForDrag(nodes: readonly CanvasNodeData[], initial: Positions, delta: Drag) {
    const targets: Box[] = [];
    let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
    for (const { id, width, height, position } of nodes) {
        const origin = initial.get(id);
        if (!origin) {
            targets.push({ x: bounds(position.x, position.x + width), y: bounds(position.y, position.y + height) });
            continue;
        }
        const x = origin.x + delta.dx, y = origin.y + delta.dy;
        left = Math.min(left, x);
        top = Math.min(top, y);
        right = Math.max(right, x + width);
        bottom = Math.max(bottom, y + height);
    }
    if (!Number.isFinite(left) || !targets.length) return null;
    return { moving: { x: bounds(left, right), y: bounds(top, bottom) }, targets };
}

function closest(moving: Range, fixed: Range, limit: number): number | null {
    let result: number | null = null;
    for (const point of moving) {
        for (const value of fixed) {
            const offset = value - point;
            if (Math.abs(offset) > limit) continue;
            result = offset;
            limit = Math.abs(offset);
        }
    }
    return result;
}

function snapAxis(moving: Range, targets: Box[], options: { axis: Axis; scale: number }): number | null {
    let result: number | null = null;
    let limit = SNAP_SCREEN_PX / options.scale;
    for (const target of targets) {
        const offset = closest(moving, target[options.axis], limit);
        if (offset === null) continue;
        result = offset;
        limit = Math.abs(offset);
    }
    return result;
}

function appendGuides(guides: AlignmentGuide[], targets: Box[], options: { axis: Axis; box: Box; overshoot: number }) {
    const { axis, box, overshoot } = options;
    const along = axis === "x" ? "y" : "x";
    for (const position of box[axis]) {
        let [start, , end] = box[along];
        let matched = false;
        for (const target of targets) {
            if (!target[axis].some((point) => Math.abs(point - position) <= EPSILON)) continue;
            start = Math.min(start, target[along][0]);
            end = Math.max(end, target[along][2]);
            matched = true;
        }
        if (matched) guides.push({ axis, position, start: start - overshoot, end: end + overshoot });
    }
}

export function computeNodeAlignment(nodes: readonly CanvasNodeData[], initial: Positions, drag: Drag) {
    const guides: AlignmentGuide[] = [];
    const { dx, dy } = drag;
    if (drag.disabled || !initial.size) return { dx, dy, guides };
    const boxes = boxesForDrag(nodes, initial, drag);
    if (!boxes) return { dx, dy, guides };
    const { moving, targets } = boxes;
    const scale = Math.max(MIN_SCALE, drag.scale);
    const x = snapAxis(moving.x, targets, { axis: "x", scale });
    const y = snapAxis(moving.y, targets, { axis: "y", scale });
    const overshoot = GUIDE_OVERSHOOT_PX / scale;
    const box = {
        x: bounds(moving.x[0] + (x ?? 0), moving.x[2] + (x ?? 0)),
        y: bounds(moving.y[0] + (y ?? 0), moving.y[2] + (y ?? 0)),
    };
    if (x !== null) appendGuides(guides, targets, { axis: "x", box, overshoot });
    if (y !== null) appendGuides(guides, targets, { axis: "y", box, overshoot });
    return { dx: dx + (x ?? 0), dy: dy + (y ?? 0), guides };
}

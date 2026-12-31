import type { AlignmentGuide } from "@/lib/canvas/alignment-guides";

export function AlignmentGuides({ guides }: { guides: AlignmentGuide[] }) {
    if (!guides.length) return null;
    return (
        <svg aria-hidden="true" className="pointer-events-none absolute left-0 top-0 z-20 h-px w-px overflow-visible" stroke="#e04096" strokeWidth={1}>
            {guides.map(({ axis, position, start, end }) => (
                <line
                    key={axis + position}
                    x1={axis === "x" ? position : start}
                    y1={axis === "x" ? start : position}
                    x2={axis === "x" ? position : end}
                    y2={axis === "x" ? end : position}
                    vectorEffect="non-scaling-stroke"
                />
            ))}
        </svg>
    );
}

import { useState } from "react";

export interface ConvergencePoint {
  deals: number;
  equity: number;
  margin: number;
}

interface ConvergenceChartProps {
  points: ConvergencePoint[];
  maxDeals: number;
}

const WIDTH = 640;
const HEIGHT = 300;
const PADDING = { top: 16, right: 18, bottom: 50, left: 46 };
const MIN_DEALS = 10;
const PLOT_WIDTH = WIDTH - PADDING.left - PADDING.right;
const PLOT_HEIGHT = HEIGHT - PADDING.top - PADDING.bottom;
const PERCENT_TICKS = [0, 25, 50, 75, 100];

function formatDeals(deals: number): string {
  return deals >= 1000 ? `${deals / 1000}k` : String(deals);
}

/** Running equity estimate with its 95% interval, on a logarithmic deal axis. */
export function ConvergenceChart({ points, maxDeals }: ConvergenceChartProps) {
  const [hovered, setHovered] = useState<ConvergencePoint | null>(null);
  const logMin = Math.log10(MIN_DEALS);
  const logMax = Math.log10(maxDeals);
  const x = (deals: number) => PADDING.left + ((Math.log10(Math.max(deals, MIN_DEALS)) - logMin) / (logMax - logMin)) * PLOT_WIDTH;
  const y = (percent: number) => PADDING.top + (1 - Math.min(100, Math.max(0, percent)) / 100) * PLOT_HEIGHT;
  const visible = points.filter((point) => point.deals >= MIN_DEALS);

  const line = visible.map((point, index) => `${index === 0 ? "M" : "L"}${x(point.deals)},${y(point.equity)}`).join("");
  const band =
    visible.length > 1
      ? visible.map((point, index) => `${index === 0 ? "M" : "L"}${x(point.deals)},${y(point.equity + point.margin)}`).join("") +
        [...visible].reverse().map((point) => `L${x(point.deals)},${y(point.equity - point.margin)}`).join("") +
        "Z"
      : "";
  const dealTicks = [10, 100, 1000, 10000, 100000].filter((tick) => tick <= maxDeals);

  const onPointerMove = (event: React.PointerEvent<SVGRectElement>) => {
    if (visible.length === 0) {
      return;
    }
    const bounds = event.currentTarget.ownerSVGElement?.getBoundingClientRect();
    if (!bounds) {
      return;
    }
    const pointerX = ((event.clientX - bounds.left) / bounds.width) * WIDTH;
    const nearest = visible.reduce((best, point) => (Math.abs(x(point.deals) - pointerX) < Math.abs(x(best.deals) - pointerX) ? point : best));
    setHovered(nearest);
  };

  return (
    <div className="relative">
      <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} className="w-full" role="img" aria-label="Equity estimate as more deals are simulated">
        {PERCENT_TICKS.map((tick) => (
          <g key={tick}>
            <line x1={PADDING.left} x2={WIDTH - PADDING.right} y1={y(tick)} y2={y(tick)} stroke="#e3e7eb" />
            <text x={PADDING.left - 8} y={y(tick) + 4} textAnchor="end" className="fill-console-steel font-mono text-[11px]">
              {tick}%
            </text>
          </g>
        ))}
        {dealTicks.map((tick) => (
          <text key={tick} x={x(tick)} y={HEIGHT - 28} textAnchor="middle" className="fill-console-steel font-mono text-[11px]">
            {formatDeals(tick)}
          </text>
        ))}
        <text x={PADDING.left + PLOT_WIDTH / 2} y={HEIGHT - 6} textAnchor="middle" className="fill-console-steel text-[11px]">
          deals (log scale)
        </text>
        <path d={band} fill="#8fdaf6" fillOpacity="0.35" />
        <path d={line} fill="none" stroke="#0b8cc4" strokeWidth="2" strokeLinejoin="round" />
        {visible.length > 0 && (
          <circle cx={x(visible[visible.length - 1].deals)} cy={y(visible[visible.length - 1].equity)} r="5" fill="#0b8cc4" stroke="#fff" strokeWidth="2" />
        )}
        {hovered && (
          <g>
            <line x1={x(hovered.deals)} x2={x(hovered.deals)} y1={PADDING.top} y2={HEIGHT - PADDING.bottom} stroke="#9aa3ad" strokeDasharray="3 3" />
            <circle cx={x(hovered.deals)} cy={y(hovered.equity)} r="5" fill="#0b8cc4" stroke="#fff" strokeWidth="2" />
          </g>
        )}
        <rect
          x={PADDING.left}
          y={PADDING.top}
          width={PLOT_WIDTH}
          height={PLOT_HEIGHT}
          fill="transparent"
          onPointerMove={onPointerMove}
          onPointerLeave={() => setHovered(null)}
        />
      </svg>
      {hovered && (
        <div
          className="pointer-events-none absolute top-2 rounded-xl border border-console-rim bg-white px-3 py-2 text-xs shadow-tile"
          style={{ left: `${Math.min(70, (x(hovered.deals) / WIDTH) * 100)}%` }}
        >
          <p className="font-bold text-console-ink">{hovered.deals.toLocaleString("en-US")} deals</p>
          <p className="text-console-soft">
            {hovered.equity.toFixed(1)}% ± {hovered.margin.toFixed(1)}
          </p>
        </div>
      )}
    </div>
  );
}

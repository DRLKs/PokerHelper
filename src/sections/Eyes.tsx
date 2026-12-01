import { useState } from "react";
import { CodeBlock, Panel, Section } from "../components/Section";
import { useInView } from "../components/useInView";
import { type Card, isRedSuit, parseCards, rankLabel, suitSymbol } from "../lib/cards";

const SCREEN_WIDTH = 800;
const SCREEN_HEIGHT = 500;

type Layer = "regions" | "cards" | "numbers";

interface FractionalRegion {
  name: string;
  left: number;
  top: number;
  right: number;
  bottom: number;
}

const REGIONS: FractionalRegion[] = [
  { name: "pot", left: 0.4, top: 0.25, right: 0.6, bottom: 0.35 },
  { name: "community", left: 0.3, top: 0.35, right: 0.7, bottom: 0.5 },
  { name: "hand", left: 0.4, top: 0.7, right: 0.6, bottom: 0.9 },
  { name: "call", left: 0.45, top: 0.85, right: 0.55, bottom: 0.95 },
  { name: "player_stack", left: 0.4, top: 0.92, right: 0.6, bottom: 0.98 },
];

interface PlacedCard {
  card: Card;
  x: number;
  y: number;
  confidence: number;
}

const CARD_WIDTH = 44;
const CARD_HEIGHT = 58;

const BOARD: PlacedCard[] = parseCards("Kd 9c 4h Jh 2s").map((card, index) => ({
  card,
  x: 262 + index * 58,
  y: 182,
  confidence: [0.97, 0.94, 0.96, 0.91, 0.88][index],
}));

const HERO: PlacedCard[] = parseCards("As Kh").map((card, index) => ({
  card,
  x: 352 + index * 52,
  y: 356,
  confidence: [0.98, 0.95][index],
}));

const NUMBERS = [
  { label: "pot", text: "Pot: 1,250", x: 400, y: 158, value: "1250.0" },
  { label: "call", text: "Call 400", x: 400, y: 450, value: "400.0" },
  { label: "player_stack", text: "1.96K", x: 400, y: 480, value: "1960.0" },
];

const SEATS = [
  { x: 120, y: 120, name: "river_rat", stack: "2,410" },
  { x: 120, y: 300, name: "Ana", stack: "880" },
  { x: 400, y: 52, name: "nit_nico", stack: "3,005" },
  { x: 680, y: 120, name: "callstation", stack: "1,120" },
  { x: 680, y: 300, name: "seat 5", stack: "empty" },
];

const OUTPUT_EXAMPLE = `{
  "status": "ok",
  "hand": ["As", "Kh"],
  "community_cards": ["Kd", "9c", "4h", "Jh", "2s"],
  "pot": 1250.0,
  "call_amount": 400.0,
  "num_opponents": 1,
  "processing_time_ms": 412.7,
  "confidence_avg": 0.94
}`;

const LABEL_TRANSLATION = [
  ["T", "c", "Tréboles (clubs)"],
  ["P", "s", "Picas (spades)"],
  ["C", "h", "Corazones (hearts)"],
  ["D", "d", "Diamantes (diamonds)"],
  ["1", "A", "Ace, stored as rank 14"],
];

const LAYER_NAMES: Record<Layer, string> = {
  regions: "Regions",
  cards: "Card boxes",
  numbers: "OCR",
};

export function Eyes() {
  const [layers, setLayers] = useState<Set<Layer>>(new Set(["regions", "cards", "numbers"]));
  const { ref, inView } = useInView<HTMLDivElement>();

  const toggle = (layer: Layer) =>
    setLayers((current) => {
      const next = new Set(current);
      if (next.has(layer)) {
        next.delete(layer);
      } else {
        next.add(layer);
      }
      return next;
    });

  return (
    <Section
      id="eyes"
      chapter="Chapter 3 · Eyes"
      title="Reading a table from pixels"
      lead={
        <>
          <p>
            The vision program captures the poker window, cuts it into regions and runs two models on the pieces: a
            YOLOv8 detector for cards and EasyOCR for amounts. Regions are fractions of the window, not pixels, so the
            same layout works at any window size. Everything runs on the CPU.
          </p>
          <p>
            Manual entry is the main way to use PokerHelper today. The vision program still sends an older format and
            reports one opponent; the version 2 snapshot from the previous chapter is the contract it is moving to.
          </p>
        </>
      }
    >
      <div ref={ref} className="tile p-3 sm:p-4">
        <div className="mb-3 flex flex-wrap items-center gap-2 px-1">
          <span className="mr-2 text-xs font-extrabold uppercase tracking-widest text-console-steel">Show</span>
          {(Object.keys(LAYER_NAMES) as Layer[]).map((layer) => (
            <button key={layer} type="button" className="pill-button" aria-pressed={layers.has(layer)} onClick={() => toggle(layer)}>
              {LAYER_NAMES[layer]}
            </button>
          ))}
        </div>
        <svg
          viewBox={`0 0 ${SCREEN_WIDTH} ${SCREEN_HEIGHT}`}
          className="w-full rounded-[18px] bg-[#1d2229]"
          role="img"
          aria-label="A mock poker window with the regions the vision program crops and the boxes it draws around each detected card"
        >
          <MockTable />
          {inView && layers.has("regions") && <RegionLayer />}
          {inView && layers.has("cards") && <CardBoxLayer />}
          {inView && layers.has("numbers") && <NumberLayer />}
          {inView && <ScanLine />}
        </svg>
        <p className="mt-3 px-1 text-xs text-console-steel">
          The window is a drawing, not a real poker client. Region fractions and the 0.5 confidence threshold are the
          defaults in <span className="code-inline">cv_sidecar.py</span>.
        </p>
      </div>

      <ol className="mt-10 grid min-w-0 gap-4 sm:grid-cols-2 lg:grid-cols-4">
        {[
          ["Capture", "mss grabs the poker window by its title. On Linux the window list comes from EWMH."],
          ["Crop", "Each region is a fraction of the window: the hand sits between 40% and 60% across and 70% to 90% down."],
          ["Detect", "YOLOv8 finds every card and labels it with rank, suit and a confidence. Boxes under 0.5 are dropped."],
          ["Read", "EasyOCR reads amounts with an allowlist of digits, $, commas and K, M, B. “1.96K” becomes 1960."],
        ].map(([title, text], index) => (
          <li key={title} className="tile p-5">
            <span className="font-mono text-sm text-sky-deep">0{index + 1}</span>
            <h3 className="mt-1 text-lg font-extrabold text-console-ink">{title}</h3>
            <p className="mt-2 text-sm leading-relaxed text-console-soft">{text}</p>
          </li>
        ))}
      </ol>

      <div className="mt-10 grid min-w-0 gap-6 lg:grid-cols-[1fr_1.1fr]">
        <Panel title="The dataset speaks Spanish">
          <p className="mb-4 text-sm leading-relaxed text-console-soft">
            The card dataset comes from Roboflow Universe and names suits by their Spanish initials. The detector
            translates each class into the notation the Rust engine parses.
          </p>
          <table className="w-full text-left text-sm">
            <thead>
              <tr className="text-xs uppercase tracking-widest text-console-steel">
                <th className="pb-2 font-extrabold">Dataset</th>
                <th className="pb-2 font-extrabold">Engine</th>
                <th className="pb-2 font-extrabold">Meaning</th>
              </tr>
            </thead>
            <tbody>
              {LABEL_TRANSLATION.map(([dataset, engine, meaning]) => (
                <tr key={dataset} className="border-t border-console-stripe">
                  <td className="py-2 font-mono text-console-ink">{dataset}</td>
                  <td className="py-2 font-mono text-sky-ink">{engine}</td>
                  <td className="py-2 text-console-soft">{meaning}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </Panel>
        <Panel title="Example of what comes out on stdout">
          <CodeBlock>{OUTPUT_EXAMPLE}</CodeBlock>
        </Panel>
      </div>
    </Section>
  );
}

function MockTable() {
  return (
    <g>
      <rect x="0" y="0" width={SCREEN_WIDTH} height="26" fill="#2b313a" />
      {[16, 34, 52].map((x) => (
        <circle key={x} cx={x} cy="13" r="5" fill="#4a525d" />
      ))}
      <text x="400" y="17" textAnchor="middle" className="fill-[#9aa3ad] font-mono text-[11px]">
        Play-money table · No-Limit Hold'em 10/20
      </text>
      <ellipse cx="400" cy="270" rx="330" ry="190" fill="#4a2e1b" />
      <ellipse cx="400" cy="270" rx="312" ry="174" fill="#1f7a4d" />
      <ellipse cx="400" cy="270" rx="312" ry="174" fill="url(#felt-shine)" />
      <defs>
        <radialGradient id="felt-shine" cx="50%" cy="40%" r="60%">
          <stop offset="0%" stopColor="#ffffff" stopOpacity="0.12" />
          <stop offset="100%" stopColor="#000000" stopOpacity="0.25" />
        </radialGradient>
      </defs>
      {SEATS.map((seat) => (
        <g key={seat.name}>
          <rect x={seat.x - 58} y={seat.y - 22} width="116" height="44" rx="22" fill="#2b313a" stroke="#4a525d" />
          <text x={seat.x} y={seat.y - 3} textAnchor="middle" className="fill-white text-[12px] font-bold">
            {seat.name}
          </text>
          <text x={seat.x} y={seat.y + 13} textAnchor="middle" className="fill-[#f2b632] font-mono text-[11px]">
            {seat.stack}
          </text>
        </g>
      ))}
      {[...BOARD, ...HERO].map((placed) => (
        <SvgCard key={`${placed.card.rank}${placed.card.suit}`} placed={placed} />
      ))}
      {NUMBERS.map((number) => (
        <text key={number.label} x={number.x} y={number.y} textAnchor="middle" className="fill-white font-mono text-[14px] font-bold">
          {number.text}
        </text>
      ))}
    </g>
  );
}

function SvgCard({ placed }: { placed: PlacedCard }) {
  const color = isRedSuit(placed.card.suit) ? "#d23a3a" : "#2b2f35";
  return (
    <g>
      <rect x={placed.x} y={placed.y} width={CARD_WIDTH} height={CARD_HEIGHT} rx="5" fill="#fff" />
      <text x={placed.x + 6} y={placed.y + 17} fill={color} className="text-[15px] font-extrabold">
        {rankLabel(placed.card.rank)}
      </text>
      <text x={placed.x + CARD_WIDTH / 2} y={placed.y + 46} textAnchor="middle" fill={color} className="text-[22px]">
        {suitSymbol(placed.card.suit)}
      </text>
    </g>
  );
}

function RegionLayer() {
  return (
    <g>
      {REGIONS.map((region) => {
        const x = region.left * SCREEN_WIDTH;
        const y = region.top * SCREEN_HEIGHT;
        const width = (region.right - region.left) * SCREEN_WIDTH;
        const height = (region.bottom - region.top) * SCREEN_HEIGHT;
        return (
          <g key={region.name} className="animate-[box-in_600ms_ease-out_both]">
            <rect x={x} y={y} width={width} height={height} fill="#34beed" fillOpacity="0.08" stroke="#8fdaf6" strokeWidth="1.5" strokeDasharray="6 5" />
            <text x={x + 4} y={y + 11} className="fill-[#8fdaf6] font-mono text-[9px]">
              {region.name}
            </text>
          </g>
        );
      })}
    </g>
  );
}

function CardBoxLayer() {
  return (
    <g>
      {[...BOARD, ...HERO].map((placed, index) => {
        const label = `${rankLabel(placed.card.rank)}${placed.card.suit} ${placed.confidence.toFixed(2)}`;
        const perimeter = 2 * (CARD_WIDTH + 8 + CARD_HEIGHT + 8);
        return (
          <g key={label} style={{ animationDelay: `${300 + index * 140}ms` }} className="animate-[box-in_500ms_ease-out_both]">
            <rect
              x={placed.x - 4}
              y={placed.y - 4}
              width={CARD_WIDTH + 8}
              height={CARD_HEIGHT + 8}
              rx="3"
              fill="none"
              stroke="#f2b632"
              strokeWidth="2.5"
              strokeDasharray={perimeter}
              style={{ ["--box-perimeter" as string]: perimeter }}
              className="animate-[box-in_700ms_ease-out_both]"
            />
            <rect x={placed.x - 4} y={placed.y - 18} width={CARD_WIDTH + 8} height="14" fill="#f2b632" />
            <text x={placed.x} y={placed.y - 8} className="fill-[#1d2229] font-mono text-[9px] font-bold">
              {label}
            </text>
          </g>
        );
      })}
    </g>
  );
}

function NumberLayer() {
  return (
    <g>
      {NUMBERS.map((number, index) => (
        <g key={number.label} style={{ animationDelay: `${1400 + index * 200}ms` }} className="animate-[box-in_500ms_ease-out_both]">
          <text x={number.x + 70} y={number.y} className="fill-[#8fdaf6] font-mono text-[11px]">
            → {number.value}
          </text>
        </g>
      ))}
    </g>
  );
}

function ScanLine() {
  return (
    <rect
      x="0"
      y="26"
      width={SCREEN_WIDTH}
      height="3"
      fill="#8fdaf6"
      style={{ ["--scan-distance" as string]: `${SCREEN_HEIGHT - 30}px` }}
      className="animate-[scan-line_1600ms_ease-in-out_1_both]"
    />
  );
}

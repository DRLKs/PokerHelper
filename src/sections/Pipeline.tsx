import { CodeBlock, Panel, Section } from "../components/Section";

const SNAPSHOT_EXAMPLE = `{
  "version": 2,
  "button_seat": 0,
  "hero_seat": 3,
  "blinds": { "small": 1, "big": 2, "ante": 0 },
  "seats": [
    { "stack": 200, "committed_this_street": 0, "status": "active", "name": "Ana" },
    { "stack": 199, "committed_this_street": 1, "status": "active" },
    { "stack": 198, "committed_this_street": 2, "status": "active" },
    { "stack": 200, "committed_this_street": 0, "status": "active" },
    { "stack": 0,   "committed_this_street": 0, "status": "empty" },
    { "stack": 194, "committed_this_street": 6, "status": "active" }
  ],
  "hero_cards": ["Ah", "Kd"],
  "board": [],
  "pot": 0
}`;

interface Program {
  name: string;
  role: string;
  language: string;
  tools: string[];
  rule: string;
}

const PROGRAMS: Program[] = [
  {
    name: "Eyes",
    role: "Reads the screen",
    language: "Python sidecar",
    tools: ["mss screen capture", "YOLOv8 card detector", "EasyOCR for amounts", "PyInstaller single binary"],
    rule: "Makes no decisions. It only reports what it sees.",
  },
  {
    name: "Brain",
    role: "Does the math",
    language: "Rust crate poker_agent",
    tools: ["Bitmask hand evaluator", "Exact or Monte Carlo equity", "Preflop charts, postflop EV", "Opponent stats"],
    rule: "Owns every rule of poker and every decision.",
  },
  {
    name: "Face",
    role: "Shows the advice",
    language: "React + Tailwind",
    tools: ["Table editor", "Advice screen", "Equity calculator", "Clean Architecture layers"],
    rule: "Only the infrastructure layer knows Tauri exists.",
  },
];

export function Pipeline() {
  return (
    <Section
      id="pipeline"
      chapter="Chapter 2 · Pipeline"
      title="Three programs at one table"
      lead={
        <p>
          A Tauri application written in Rust hosts everything. It starts the vision program as a child process,
          talks to it through <span className="code-inline">stdin</span> and <span className="code-inline">stdout</span>{" "}
          in JSON, and sends the advice to the React window as an event. Each part can be tested alone: the vision code
          against a folder of screenshots, the engine against known equities, the UI against fake adapters.
        </p>
      }
    >
      <div className="grid min-w-0 items-stretch gap-3 lg:grid-cols-[1fr_auto_1fr_auto_1fr]">
        <ProgramCard program={PROGRAMS[0]} />
        <Link top="snapshot JSON" bottom="command JSON" />
        <ProgramCard program={PROGRAMS[1]} highlighted />
        <Link top="advice event" bottom="observe_table" />
        <ProgramCard program={PROGRAMS[2]} />
      </div>

      <div className="mt-10 grid min-w-0 gap-6">
        <Panel title="One frame of the table, as the Eyes report it">
          <CodeBlock>{SNAPSHOT_EXAMPLE}</CodeBlock>
        </Panel>
        <Panel title="What the Brain does with a frame">
          <ol className="grid min-w-0 gap-5 sm:grid-cols-2 lg:grid-cols-5">
            {[
              ["Rebuild the hand", "A hand tracker compares the frame with the previous one. A stack that drops by 6 on seat 5 means seat 5 put in 6 chips."],
              ["Assign positions", "Seats get positions from the button. With fewer than six players the early positions disappear first."],
              ["Estimate ranges", "Each opponent gets a range of hands from their actions, then narrows it street by street."],
              ["Compare actions", "Fold, check or call, and each bet size get an expected value in chips. The highest one wins."],
              ["Answer", "The advice says what to do, how much, why in one sentence, and what to do if someone raises."],
            ].map(([title, text], index) => (
              <li key={title} className="flex gap-3 lg:flex-col">
                <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-sky font-extrabold text-white">
                  {index + 1}
                </span>
                <span>
                  <span className="block font-extrabold text-console-ink">{title}</span>
                  <span className="block text-sm leading-relaxed text-console-soft">{text}</span>
                </span>
              </li>
            ))}
          </ol>
        </Panel>
      </div>
    </Section>
  );
}

function ProgramCard({ program, highlighted = false }: { program: Program; highlighted?: boolean }) {
  return (
    <article className={`tile flex flex-col p-5 ${highlighted ? "border-2 border-sky" : ""}`}>
      <p className="eyebrow">{program.language}</p>
      <h3 className="mt-1 text-2xl font-extrabold text-console-ink">{program.name}</h3>
      <p className="text-sm font-bold text-console-soft">{program.role}</p>
      <ul className="mt-4 flex-1 space-y-1.5 text-sm text-console-soft">
        {program.tools.map((tool) => (
          <li key={tool} className="flex items-center gap-2">
            <span className="h-2 w-2 shrink-0 rounded-full bg-sky" aria-hidden="true" />
            {tool}
          </li>
        ))}
      </ul>
      <p className="mt-4 rounded-2xl bg-console-stripe px-3 py-2 text-xs font-bold text-console-ink">{program.rule}</p>
    </article>
  );
}

function Link({ top, bottom }: { top: string; bottom: string }) {
  return (
    <div className="flex items-center justify-center py-1 lg:w-28 lg:py-0">
      <p className="flex gap-4 font-mono text-xs text-console-soft lg:hidden">
        <span>↓ {top}</span>
        <span>↑ {bottom}</span>
      </p>
      <svg viewBox="0 0 112 120" className="hidden h-24 w-28 lg:block" role="img" aria-label={`${top} one way, ${bottom} the other`}>
        <path d="M6 44H106" stroke="#9aa3ad" strokeWidth="2" strokeDasharray="4 5" />
        <path d="M100 38l6 6-6 6" fill="none" stroke="#9aa3ad" strokeWidth="2" />
        <path d="M106 76H6" stroke="#9aa3ad" strokeWidth="2" strokeDasharray="4 5" />
        <path d="M12 70l-6 6 6 6" fill="none" stroke="#9aa3ad" strokeWidth="2" />
        <circle r="5" fill="#f2b632">
          <animateMotion dur="1.8s" repeatCount="indefinite" path="M6 44H106" />
        </circle>
        <circle r="5" fill="#34beed">
          <animateMotion dur="1.8s" begin="0.9s" repeatCount="indefinite" path="M106 76H6" />
        </circle>
        <text x="56" y="30" textAnchor="middle" className="fill-console-soft font-mono text-[10px]">{top}</text>
        <text x="56" y="100" textAnchor="middle" className="fill-console-soft font-mono text-[10px]">{bottom}</text>
      </svg>
    </div>
  );
}

import type { ReactNode } from "react";

interface SectionProps {
  id: string;
  chapter: string;
  title: string;
  lead: ReactNode;
  children: ReactNode;
}

export function Section({ id, chapter, title, lead, children }: SectionProps) {
  return (
    <section id={id} data-chapter={id} className="scroll-mt-8 px-4 py-20 sm:px-8 lg:py-28 lg:pr-64 xl:pr-72">
      <div className="mx-auto max-w-5xl">
        <p className="eyebrow">{chapter}</p>
        <h2 className="mt-2 text-3xl font-extrabold tracking-tight text-console-ink sm:text-5xl">{title}</h2>
        <div className="prose-block mt-6 max-w-3xl text-lg">{lead}</div>
        <div className="mt-10">{children}</div>
      </div>
    </section>
  );
}

interface PanelProps {
  title?: string;
  children: ReactNode;
  className?: string;
}

export function Panel({ title, children, className = "" }: PanelProps) {
  return (
    <figure className={`tile min-w-0 p-5 sm:p-7 ${className}`}>
      {title && <figcaption className="mb-4 text-sm font-extrabold uppercase tracking-widest text-console-steel">{title}</figcaption>}
      {children}
    </figure>
  );
}

export function CodeBlock({ children }: { children: string }) {
  return (
    <pre className="overflow-x-auto rounded-2xl border border-console-rim bg-console-ink p-4 font-mono text-[13px] leading-relaxed text-sky-glow">
      <code>{children}</code>
    </pre>
  );
}

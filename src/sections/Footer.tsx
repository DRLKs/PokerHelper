export function Footer() {
  return (
    <footer className="px-4 pb-16 pt-8 sm:px-8 lg:pr-64 xl:pr-72">
      <div className="tile-glass mx-auto max-w-5xl p-6 sm:p-8">
        <div className="grid min-w-0 gap-6 sm:grid-cols-[1.4fr_1fr]">
          <div>
            <p className="text-2xl font-extrabold text-console-ink">
              Poker<span className="text-sky">Helper</span>
            </p>
            <p className="mt-3 text-sm leading-relaxed text-console-soft">
              A learning project in poker mathematics, Rust, computer vision and desktop architecture. Equity figures are
              estimates and none of this is financial advice. Use it for study, play money and home games; real-money
              sites ban real-time assistance.
            </p>
          </div>
          <ul className="space-y-2 text-sm font-bold">
            {[
              ["Source code", "https://github.com/DRLKs/PokerHelper"],
              ["Strategy plan", "https://github.com/DRLKs/PokerHelper/blob/main/docs/STRATEGY_PLAN.md"],
              ["Card dataset on Roboflow", "https://universe.roboflow.com/poker-nnnrc/poker-cards-nesyh/dataset/6"],
            ].map(([label, href]) => (
              <li key={href}>
                <a href={href} className="text-sky-ink underline decoration-sky-light decoration-2 underline-offset-4 hover:text-sky-deep">
                  {label}
                </a>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </footer>
  );
}

import { BottomBar } from "./components/BottomBar";
import { ScrollCard } from "./components/ScrollCard";
import { Footer } from "./sections/Footer";
import { Hero } from "./sections/Hero";
import { Pipeline } from "./sections/Pipeline";
import { Eyes } from "./sections/Eyes";
import { Bits } from "./sections/Bits";
import { MonteCarlo } from "./sections/MonteCarlo";
import { Ranges } from "./sections/Ranges";
import { PriceAndEv } from "./sections/PriceAndEv";
import { Opponents } from "./sections/Opponents";
import { Simulator } from "./sections/Simulator";
import { useActiveChapter } from "./useActiveChapter";

export function App() {
  const activeChapter = useActiveChapter();
  return (
    <>
      <ScrollCard chapterCard={activeChapter.card} chapterTitle={activeChapter.title} />
      <main className="pb-24">
        <Hero />
        <Pipeline />
        <Eyes />
        <Bits />
        <MonteCarlo />
        <Ranges />
        <PriceAndEv />
        <Opponents />
        <Simulator />
        <Footer />
      </main>
      <BottomBar activeChapter={activeChapter} />
    </>
  );
}

import { useEffect, useState } from "react";
import { CHAPTERS, type Chapter } from "./chapters";

export function useActiveChapter(): Chapter {
  const [activeId, setActiveId] = useState(CHAPTERS[0].id);

  useEffect(() => {
    const observer = new IntersectionObserver(
      (entries) => {
        const visible = entries.filter((entry) => entry.isIntersecting);
        if (visible.length > 0) {
          setActiveId((visible[0].target as HTMLElement).dataset.chapter ?? CHAPTERS[0].id);
        }
      },
      { rootMargin: "-45% 0px -50% 0px" },
    );
    document.querySelectorAll<HTMLElement>("[data-chapter]").forEach((element) => observer.observe(element));
    return () => observer.disconnect();
  }, []);

  return CHAPTERS.find((chapter) => chapter.id === activeId) ?? CHAPTERS[0];
}

import { useMemo } from "react";
import { renderMarkdown, splitFrontmatter } from "../markdown";

type Props = {
  content: string;
  exists: (title: string) => boolean;
  onOpenLink: (title: string) => void;
};

export function Preview({ content, exists, onOpenLink }: Props) {
  const html = useMemo(() => renderMarkdown(splitFrontmatter(content).body, exists), [content, exists]);
  return (
    <div
      className="h-full overflow-y-auto px-10 py-8"
      onClick={(e) => {
        const link = (e.target as HTMLElement).closest<HTMLElement>(".wikilink");
        if (link?.dataset.title) onOpenLink(link.dataset.title);
      }}
    >
      <article className="md" dangerouslySetInnerHTML={{ __html: html }} />
    </div>
  );
}

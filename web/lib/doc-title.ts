// A doc's title for the browser tab on its page (app/d): a markdown doc's
// frontmatter `title`, else its first H1; an HTML doc's <title>, else its
// first <h1>; else the file name. Pure, so it is unit tested.
import { docKind } from "./doc-render";
import { splitFrontmatter } from "./store";

/** The tab title of a portal page: "Axe OS · <what it shows>". */
export const tabTitle = (what?: string | null) => (what ? `Axe OS · ${what}` : "Axe OS");

export function docTitle(path: string, content = "", contentType?: string): string {
  const name = path.slice(path.lastIndexOf("/") + 1) || path;
  const kind = docKind(path, content, contentType);
  const title =
    kind === "markdown" ? markdownTitle(content) : kind === "html" ? htmlTitle(content) : "";
  return oneLine(title) || name;
}

function markdownTitle(text: string): string {
  const { meta, body } = splitFrontmatter(text);
  const fm = meta.find(([k]) => k.toLowerCase() === "title")?.[1];
  if (fm?.trim()) return fm;
  let fence = "";
  for (const line of body.split(/\r?\n/)) {
    const f = line.match(/^ {0,3}(`{3,}|~{3,})/);
    if (f) {
      if (!fence) fence = f[1][0];
      else if (f[1][0] === fence) fence = "";
      continue;
    }
    if (fence) continue;
    const h = line.match(/^ {0,3}#[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$/);
    if (h && h[1].trim()) return plainInline(h[1]);
  }
  return "";
}

// Inline markdown to its text: links to their label, emphasis and code marks
// dropped.
const plainInline = (s: string) =>
  s
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/(\*\*|__|\*|_|`)(.+?)\1/g, "$2");

function htmlTitle(html: string): string {
  for (const re of [/<title[^>]*>([\s\S]*?)<\/title>/i, /<h1[^>]*>([\s\S]*?)<\/h1>/i]) {
    const text = entities((html.match(re)?.[1] || "").replace(/<[^>]*>/g, ""));
    if (text.trim()) return text;
  }
  return "";
}

const ENTITIES: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " " };
const entities = (s: string) =>
  s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (m, e: string) => {
    if (e[0] !== "#") return ENTITIES[e.toLowerCase()] ?? m;
    const n = e[1] === "x" || e[1] === "X" ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10);
    try {
      return String.fromCodePoint(n);
    } catch {
      return m;
    }
  });

const oneLine = (s: string) => s.replace(/\s+/g, " ").trim();

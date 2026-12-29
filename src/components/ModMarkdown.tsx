import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import rehypeRaw from "rehype-raw";
import { openUrl } from "@tauri-apps/plugin-opener";
import { isTauriRuntime } from "../api/tauri";

async function openExternalLink(href?: string) {
  if (!href) return;
  const trimmed = href.trim();
  if (!/^https?:\/\//i.test(trimmed)) return;
  if (isTauriRuntime()) {
    try {
      await openUrl(trimmed);
      return;
    } catch {
      // fall through to browser open
    }
  }
  window.open(trimmed, "_blank", "noopener,noreferrer");
}

const FORBIDDEN_TAGS = new Set([
  "script",
  "iframe",
  "object",
  "embed",
  "style",
  "link",
  "meta",
  "base",
  "form",
  "input",
  "button",
  "textarea",
  "select",
  "svg",
  "math",
]);

function sanitizeHastNode(node: any) {
  if (!node || typeof node !== "object") return;
  if (Array.isArray(node.children)) {
    node.children = node.children.filter((child: any) => {
      if (child?.type === "element" && typeof child.tagName === "string") {
        if (FORBIDDEN_TAGS.has(child.tagName.toLowerCase())) return false;
      }
      return true;
    });
    for (const child of node.children) {
      sanitizeHastNode(child);
    }
  }
  if (node.properties && typeof node.properties === "object") {
    for (const key of Object.keys(node.properties)) {
      const lower = key.toLowerCase();
      if (lower.startsWith("on") || lower === "srcdoc") {
        delete node.properties[key];
      } else if (lower === "href" || lower === "src") {
        const val = String(node.properties[key] ?? "").trim();
        if (/^(javascript|vbscript|data):/i.test(val)) {
          delete node.properties[key];
        }
      }
    }
  }
}

function rehypeStripUnsafe() {
  return (tree: any) => {
    sanitizeHastNode(tree);
  };
}

function safeUrlTransform(url: string): string {
  const trimmed = url.trim();
  if (/^(https?:|mailto:|#)/i.test(trimmed)) return trimmed;
  return "";
}

export function ModMarkdown({ content, className = "" }: { content: string; className?: string }) {
  return (
    <div
      className={`mod-markdown break-words text-sm leading-relaxed text-muted ${className}`}
    >
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        rehypePlugins={[rehypeRaw, rehypeStripUnsafe]}
        urlTransform={safeUrlTransform}
        components={{
          a: ({ href, children, ...props }) => (
            <a
              {...props}
              href={href}
              onClick={(e) => {
                if (href && /^https?:\/\//i.test(href.trim())) {
                  e.preventDefault();
                  void openExternalLink(href);
                }
              }}
              className="text-warm underline decoration-warm/40 underline-offset-2 transition-colors hover:decoration-warm [&>img]:inline-block [&>img]:mr-1.5 [&>img]:my-1"
              rel="noreferrer"
            >
              {children}
            </a>
          ),
          img: ({ src, alt, ...props }) => (
            <img
              {...props}
              src={src}
              alt={alt ?? ""}
              loading="lazy"
              className="my-1 inline-block max-w-full rounded-lg align-middle"
            />
          ),
          h1: ({ children }) => (
            <h1 className="mb-2 mt-4 border-b border-edge pb-1 text-xl font-semibold text-ink first:mt-0">
              {children}
            </h1>
          ),
          h2: ({ children }) => (
            <h2 className="mb-2 mt-4 border-b border-edge pb-1 text-lg font-semibold text-ink first:mt-0">
              {children}
            </h2>
          ),
          h3: ({ children }) => (
            <h3 className="mb-1.5 mt-3 text-base font-semibold text-ink first:mt-0">
              {children}
            </h3>
          ),
          h4: ({ children }) => (
            <h4 className="mb-1 mt-2.5 text-sm font-semibold text-ink first:mt-0">
              {children}
            </h4>
          ),
          p: ({ children }) => (
            <p className="mb-2.5 leading-relaxed last:mb-0">{children}</p>
          ),
          ul: ({ children }) => (
            <ul className="mb-2.5 list-disc space-y-1 pl-5 last:mb-0">{children}</ul>
          ),
          ol: ({ children }) => (
            <ol className="mb-2.5 list-decimal space-y-1 pl-5 last:mb-0">{children}</ol>
          ),
          li: ({ children }) => <li className="leading-relaxed">{children}</li>,
          blockquote: ({ children }) => (
            <blockquote className="my-2.5 rounded-r-lg border-l-2 border-accent/60 bg-carbon px-3 py-2 text-muted">
              {children}
            </blockquote>
          ),
          hr: () => <hr className="my-4 border-edge" />,
          strong: ({ children }) => (
            <strong className="font-semibold text-ink">{children}</strong>
          ),
          em: ({ children }) => <em className="italic text-ink/90">{children}</em>,
          code: ({ className: codeClass, children, ...props }) => {
            const isBlock = !!codeClass && codeClass.includes("language-");
            if (isBlock) {
              return (
                <code
                  {...props}
                  className={`${codeClass} font-mono text-xs text-ink`}
                >
                  {children}
                </code>
              );
            }
            return (
              <code
                {...props}
                className="rounded bg-carbon px-1.5 py-0.5 font-mono text-xs text-ink border border-edge"
              >
                {children}
              </code>
            );
          },
          pre: ({ children }) => (
            <pre className="my-2.5 overflow-x-auto rounded-lg border border-edge bg-carbon p-3 font-mono text-xs leading-relaxed text-ink">
              {children}
            </pre>
          ),
          table: ({ children }) => (
            <div className="my-3 overflow-x-auto rounded-lg border border-edge">
              <table className="w-full border-collapse text-left text-xs">
                {children}
              </table>
            </div>
          ),
          thead: ({ children }) => (
            <thead className="bg-carbon text-ink">{children}</thead>
          ),
          th: ({ children }) => (
            <th className="border-b border-edge px-3 py-2 font-semibold">{children}</th>
          ),
          td: ({ children }) => (
            <td className="border-b border-edge/60 px-3 py-2">{children}</td>
          ),
          details: ({ children }) => (
            <details className="my-2 rounded-lg border border-edge bg-carbon px-3 py-2">
              {children}
            </details>
          ),
          summary: ({ children }) => (
            <summary className="cursor-pointer font-medium text-ink">{children}</summary>
          ),
        }}
      >
        {content}
      </ReactMarkdown>
    </div>
  );
}

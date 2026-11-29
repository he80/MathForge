// A small, safe Markdown renderer for text boxes. It builds React elements (never raw HTML),
// so text pasted from elsewhere cannot inject markup or scripts.
//
// Supports: # / ## / ### headings, paragraphs (single line breaks kept), **bold**, *italic*,
// _italic_, `code`, [links](https://…), - / * bullet lists, 1. numbered lists, > quotes, ---.
import { Fragment, type ReactNode } from "react";

const INLINE = /(`[^`]+`)|(\*\*[^*]+\*\*)|(\*[^*\s][^*]*\*|_[^_\s][^_]*_)|(\[[^\]]+\]\((https?:\/\/[^)\s]+)\))/g;

function inline(text: string): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  let k = 0;
  for (const m of text.matchAll(INLINE)) {
    const i = m.index ?? 0;
    if (i > last) out.push(text.slice(last, i));
    const [whole, code, bold, italic, link, href] = m;
    if (code) out.push(<code key={k++}>{code.slice(1, -1)}</code>);
    else if (bold) out.push(<strong key={k++}>{inline(bold.slice(2, -2))}</strong>);
    else if (italic) out.push(<em key={k++}>{inline(italic.slice(1, -1))}</em>);
    else if (link && href) {
      const label = link.slice(1, link.indexOf("]("));
      out.push(
        <a key={k++} href={href} target="_blank" rel="noopener noreferrer">
          {label}
        </a>,
      );
    } else out.push(whole);
    last = i + whole.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

function lines(texts: string[]): ReactNode {
  return texts.map((t, i) => (
    <Fragment key={i}>
      {i > 0 && <br />}
      {inline(t)}
    </Fragment>
  ));
}

export function Markdown({ source }: { source: string }) {
  const blocks: ReactNode[] = [];
  const rows = source.split("\n");
  let i = 0;
  let k = 0;
  const take = (re: RegExp) => {
    const items: string[] = [];
    while (i < rows.length) {
      const m = re.exec(rows[i]!);
      if (!m) break;
      items.push(m[1] ?? "");
      i++;
    }
    return items;
  };
  while (i < rows.length) {
    const row = rows[i]!;
    const heading = /^(#{1,3})\s+(.*)$/.exec(row);
    if (!row.trim()) {
      i++;
    } else if (heading) {
      const level = heading[1]!.length;
      const body = inline(heading[2]!);
      blocks.push(level === 1 ? <h1 key={k++}>{body}</h1> : level === 2 ? <h2 key={k++}>{body}</h2> : <h3 key={k++}>{body}</h3>);
      i++;
    } else if (/^\s*---+\s*$/.test(row)) {
      blocks.push(<hr key={k++} />);
      i++;
    } else if (/^\s*[-*]\s+/.test(row)) {
      blocks.push(
        <ul key={k++}>
          {take(/^\s*[-*]\s+(.*)$/).map((t, j) => (
            <li key={j}>{inline(t)}</li>
          ))}
        </ul>,
      );
    } else if (/^\s*\d+\.\s+/.test(row)) {
      blocks.push(
        <ol key={k++}>
          {take(/^\s*\d+\.\s+(.*)$/).map((t, j) => (
            <li key={j}>{inline(t)}</li>
          ))}
        </ol>,
      );
    } else if (/^>\s?/.test(row)) {
      blocks.push(<blockquote key={k++}>{lines(take(/^>\s?(.*)$/))}</blockquote>);
    } else {
      const para: string[] = [];
      while (
        i < rows.length &&
        rows[i]!.trim() &&
        !/^(#{1,3}\s|\s*[-*]\s|\s*\d+\.\s|>|\s*---+\s*$)/.test(rows[i]!)
      ) {
        para.push(rows[i]!);
        i++;
      }
      blocks.push(<p key={k++}>{lines(para)}</p>);
    }
  }
  return <div className="md">{blocks}</div>;
}

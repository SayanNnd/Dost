// Turns the markdown of the model into elements. It never makes HTML from text, so an answer cannot put code in the page.
const make = (tag, ...inside) => {
  const el = document.createElement(tag);
  el.append(...inside);
  return el;
};

/** Bold, italic, code and links in one line. */
function words(text) {
  const out = [];
  const mark = /`([^`]+)`|\*\*([^*]+)\*\*|\[([^\]]+)\]\((https:\/\/[^\s)]+)\)|(?<![\w*])\*([^*\s][^*]*)\*(?![\w*])/g;
  let at = 0;
  for (const m of text.matchAll(mark)) {
    out.push(text.slice(at, m.index));
    if (m[1]) out.push(make('code', m[1]));
    else if (m[2]) out.push(make('strong', ...words(m[2])));
    else if (m[3]) out.push(Object.assign(make('a', m[3]), { href: m[4], target: '_blank', rel: 'noreferrer', title: m[4] }));
    else out.push(make('em', m[5]));
    at = m.index + m[0].length;
  }
  out.push(text.slice(at));
  return out.filter(Boolean);
}

export function markdown(text) {
  const out = [];
  let list = null;
  let lines = [];
  const flush = () => {
    if (lines.length) out.push(make('p', ...lines.flatMap((line, i) => (i ? [make('br'), ...words(line)] : words(line)))));
    lines = [];
  };
  const all = text.replaceAll('\r', '').split('\n');
  for (let i = 0; i < all.length; i++) {
    const line = all[i];
    const fence = line.match(/^\s*```(.*)$/);
    if (fence) {
      flush();
      list = null;
      const code = [];
      while (++i < all.length && !/^\s*```\s*$/.test(all[i])) code.push(all[i]);
      out.push(make('pre', make('code', code.join('\n'))));
      continue;
    }
    const item = line.match(/^\s*(?:[-*•]|(\d+)[.)])\s+(.*)$/);
    if (item) {
      flush();
      const tag = item[1] ? 'ol' : 'ul';
      if (list?.localName !== tag) {
        list = make(tag);
        if (item[1]) list.start = Number(item[1]);
        out.push(list);
      }
      list.append(make('li', ...words(item[2])));
      continue;
    }
    if (!line.trim()) { flush(); continue; } // An empty line between two items does not end the list.
    const title = line.match(/^#{1,6}\s+(.*)$/);
    if (list && /^\s{2,}/.test(line)) { list.lastElementChild.append(make('br'), ...words(line.trim())); continue; }
    list = null;
    if (title) { flush(); out.push(make('h3', ...words(title[1]))); } else if (/^\s*([-*_])\1{2,}\s*$/.test(line)) { flush(); out.push(make('hr')); } else lines.push(line);
  }
  flush();
  return out;
}

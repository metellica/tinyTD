// 任务笔记：Markdown ⇄ HTML（无第三方依赖）
//
// - render：阅读用，完整渲染：# ~ ###### 标题、多级列表、任务框 - [ ]、表格、引用、分隔线、``` 代码块、
//   **粗体**、*斜体*、~~删除线~~、`代码`、[文字](链接)、![](图片)、裸链接、
//   [原文件名](<编号>/<文件>) 笔记里的文件（显示为行内的文件卡片）
// - toHtml / fromHtml：编辑器用。编辑器里每一行对应文件里的一行；编辑器表示不了的（表格、少见的链接、
//   转义字符）原样保留，保证只改一个字时其余内容不变。粘贴进来的其他格式（颜色、字号等）一律丢弃。
const MD = (() => {
  const ESC_HTML = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' };
  const esc = (s) => s.replace(/[&<>"]/g, (c) => ESC_HTML[c]);
  // 笔记自己的图片 / 文件：<编号>/<文件名>，与后端校验一致
  const NOTE_IMG = /^[0-9a-z]{4,16}\/[0-9a-z-]{1,40}\.(png|jpe?g|gif|webp)$/;
  const NOTE_FILE = /^[0-9a-z]{4,16}\/[0-9a-z-]{1,40}(\.[0-9a-z]{1,10})?$/;
  const SAFE_URL = /^(https?:\/\/|mailto:)/i;
  const PUNCT = /[!-/:-@[-`{-~]/;
  const BARE_URL = /^https?:\/\/[^\s<>"'`]*[^\s<>"'`.,;:!?)\]}，。；：！？、）】」』]/;
  // 分隔：暂停「⏸ 时间」、agent 追加「🤖 时间」、冲突时保留的「⇄ 我的版本 时间」
  const STAMP = /^(⏸|🤖|⇄)/;
  const LANG = /^[\w+#.-]{0,20}$/; // 代码块语言标记，如 ```js
  const FENCE = /^\s{0,3}(```|~~~)\s*(\S*)/;
  const HEADING = /^(#{1,6})\s+(.*)$/;
  const LIST = /^(\s*)([-*+]|\d{1,9}[.)])\s+(.*)$/;
  const HR = /^\s{0,3}([-*_])(\s*\1){2,}\s*$/;
  const QUOTE = /^\s{0,3}>\s?(.*)$/;
  const TASK = /^\[([ xX])\]\s+(.*)$/;
  const TABLE_SEP = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;
  // fromHtml 会重新转义的字符；其他被转义的字符（如 \_ \|）在编辑器里单独标记，存回时保留反斜杠
  const REESC = /[\\`*~[\]]/;

  // 找到 from 之后第一个未被反斜杠转义的 token
  function findClose(s, token, from) {
    for (let i = from; i < s.length; i++) {
      if (s[i] === '\\') { i++; continue; }
      if (s.startsWith(token, i)) return i;
    }
    return -1;
  }

  /** 笔记里的文件：行内的一整块（不可在里面编辑，退格整块删除），data-src 为 <编号>/<文件名> */
  function fileChip(rel, name) {
    const ext = /\.([0-9a-z]+)$/.exec(rel)?.[1] || '';
    return `<span class="att" contenteditable="false" data-src="${esc(rel)}" data-ext="${esc(ext)}">${esc(name)}</span>`;
  }

  function inline(s, imgSrc) {
    let out = '';
    let i = 0;
    while (i < s.length) {
      const c = s[i];
      if (c === '\\' && PUNCT.test(s[i + 1] || '')) {
        const ch = s[i + 1];
        out += REESC.test(ch) ? esc(ch) : `<span class="md-esc">${esc(ch)}</span>`;
        i += 2;
        continue;
      }
      if (c === '`') {
        const j = s.indexOf('`', i + 1);
        if (j > i + 1) {
          out += `<code>${esc(s.slice(i + 1, j))}</code>`;
          i = j + 1;
          continue;
        }
      }
      const pair = s.startsWith('**', i) ? ['**', 'b'] : s.startsWith('~~', i) ? ['~~', 's'] : c === '*' ? ['*', 'i'] : null;
      if (pair) {
        const [tok, tag] = pair;
        const j = findClose(s, tok, i + tok.length);
        if (j > i + tok.length) {
          out += `<${tag}>${inline(s.slice(i + tok.length, j), imgSrc)}</${tag}>`;
          i = j + tok.length;
          continue;
        }
      }
      if (c === '!' || c === '[') {
        const m = /^(!?)\[((?:\\.|[^\]\\])*)\]\(([^)\s]+)\)/.exec(s.slice(i));
        if (m) {
          const [all, bang, label, url] = m;
          if (bang && NOTE_IMG.test(url)) out += `<img src="${esc(imgSrc(url))}" data-src="${esc(url)}" alt="">`;
          else if (NOTE_FILE.test(url)) out += fileChip(url, label.replace(/\\(.)/g, '$1') || url.split('/')[1]);
          else if (SAFE_URL.test(url) && !bang) out += `<a href="${esc(url)}">${inline(label, imgSrc) || esc(url)}</a>`;
          // 远程图片、相对路径等：不加载、不当链接打开，但原样保留
          else out += `<span class="md-link" data-md-href="${esc(url)}"${bang ? ' data-img="1"' : ''}>${inline(label, imgSrc) || esc(url)}</span>`;
          i += all.length;
          continue;
        }
      }
      if (c === 'h' && (i === 0 || /[\s(（]/.test(s[i - 1]))) {
        const m = BARE_URL.exec(s.slice(i));
        if (m) {
          out += `<a href="${esc(m[0])}">${esc(m[0])}</a>`;
          i += m[0].length;
          continue;
        }
      }
      out += esc(c);
      i++;
    }
    return out;
  }

  const splitLines = (md) => md.replace(/\r\n?/g, '\n').replace(/\n+$/, '').split('\n');
  const indentOf = (s) => s.replace(/\t/g, '    ').length;
  const isTableStart = (lines, k) =>
    lines[k].includes('|') && k + 1 < lines.length && lines[k + 1].includes('|') && lines[k + 1].includes('-') && TABLE_SEP.test(lines[k + 1]);
  // 表格连续的行：都含 |、不空
  function tableEnd(lines, k) {
    let j = k + 2;
    while (j < lines.length && lines[j].trim() && lines[j].includes('|')) j++;
    return j;
  }
  function headingHtml(m, at, imgSrc) {
    const n = m[1].length;
    const cls = STAMP.test(m[2]) ? ' class="stamp"' : '';
    return `<h${n}${cls}${at}>${inline(m[2], imgSrc) || '<br>'}</h${n}>`;
  }

  /** 多级列表：按缩进开合 <ul>/<ol>；item(内容, 行号) 返回 <li> 里的 HTML */
  function listBuilder(out) {
    const stack = []; // { indent, tag }
    const top = () => stack[stack.length - 1];
    return {
      add(m, k, item) {
        const indent = indentOf(m[1]);
        const tag = /\d/.test(m[2]) ? 'ol' : 'ul';
        while (stack.length && top().indent > indent) out.html += `</li></${stack.pop().tag}>`;
        if (stack.length && top().indent === indent && top().tag !== tag) out.html += `</li></${stack.pop().tag}>`;
        else if (stack.length && top().indent === indent) out.html += '</li>';
        if (!stack.length || top().indent < indent) {
          const num = parseInt(m[2], 10);
          out.html += `<${tag}${tag === 'ol' && num !== 1 ? ` start="${num}"` : ''}>`;
          stack.push({ indent, tag });
        }
        out.html += item(m[3], k);
      },
      close() {
        while (stack.length) out.html += `</li></${stack.pop().tag}>`;
      },
    };
  }

  /** Markdown -> 编辑器 HTML；imgSrc 把 `<编号>/<文件名>` 映射成可显示的 URL */
  function toHtml(md, imgSrc) {
    const lines = splitLines(md);
    const out = { html: '' };
    const list = listBuilder(out);
    for (let k = 0; k < lines.length; k++) {
      const line = lines[k];
      const at = ` data-line="${k}"`;
      let m;
      if ((m = /^```\s*(\S*)/.exec(line))) {
        list.close();
        const buf = [];
        for (k++; k < lines.length && !/^```\s*$/.test(lines[k]); k++) buf.push(lines[k]);
        const lang = LANG.test(m[1]) ? m[1] : '';
        out.html += `<pre${at}${lang ? ` data-lang="${esc(lang)}"` : ''}>${esc(buf.join('\n')) || '<br>'}</pre>`;
      } else if ((m = FENCE.exec(line))) {
        // 缩进的、~~~ 的代码块：连同围栏按原文编辑，存回时一字不改
        list.close();
        const close = new RegExp(`^\\s{0,3}${m[1]}\\s*$`);
        let end = k + 1;
        while (end < lines.length && !close.test(lines[end])) end++;
        end = Math.min(end + 1, lines.length);
        out.html += `<pre class="md-raw"${at}>${esc(lines.slice(k, end).join('\n'))}</pre>`;
        k = end - 1;
      } else if (isTableStart(lines, k) || HR.test(line)) {
        // 表格、分隔线在编辑器里按原文编辑（等宽、不换行），存回时一字不改
        list.close();
        const end = HR.test(line) ? k + 1 : tableEnd(lines, k);
        out.html += `<pre class="md-raw"${at}>${esc(lines.slice(k, end).join('\n'))}</pre>`;
        k = end - 1;
      } else if ((m = HEADING.exec(line))) {
        list.close();
        out.html += headingHtml(m, at, imgSrc);
      } else if ((m = LIST.exec(line))) {
        list.add(m, k, (text, n) => `<li data-line="${n}">${inline(text, imgSrc) || '<br>'}`);
      } else {
        list.close();
        out.html += `<div${at}>${inline(line, imgSrc) || '<br>'}</div>`;
      }
    }
    list.close();
    return out.html;
  }

  /* ---------- 阅读视图 ---------- */

  // 表格的一行拆成单元格（\| 不算分隔）
  function cells(row) {
    let s = row.trim();
    if (s.startsWith('|')) s = s.slice(1);
    if (s.endsWith('|') && !s.endsWith('\\|')) s = s.slice(0, -1);
    const out = [];
    let cur = '';
    for (let i = 0; i < s.length; i++) {
      if (s[i] === '\\' && s[i + 1] === '|') {
        cur += '\\|';
        i++;
      } else if (s[i] === '|') {
        out.push(cur.trim());
        cur = '';
      } else cur += s[i];
    }
    out.push(cur.trim());
    return out;
  }

  function tableHtml(lines, at, imgSrc) {
    const align = cells(lines[1]).map((c) => (/^:-+:$/.test(c) ? 'center' : /^-+:$/.test(c) ? 'right' : /^:-+$/.test(c) ? 'left' : ''));
    const row = (line, tag) =>
      `<tr>${cells(line)
        .map((c, i) => `<${tag}${align[i] ? ` style="text-align:${align[i]}"` : ''}>${inline(c, imgSrc)}</${tag}>`)
        .join('')}</tr>`;
    const body = lines.slice(2).map((l) => row(l, 'td')).join('');
    return `<div class="table-wrap"${at}><table><thead>${row(lines[0], 'th')}</thead>${body ? `<tbody>${body}</tbody>` : ''}</table></div>`;
  }

  function renderLines(lines, base, imgSrc) {
    const out = { html: '' };
    const list = listBuilder(out);
    for (let k = 0; k < lines.length; k++) {
      const line = lines[k];
      const n = base + k;
      const at = ` data-line="${n}"`;
      let m;
      if ((m = FENCE.exec(line))) {
        list.close();
        const close = new RegExp(`^\\s{0,3}${m[1]}\\s*$`);
        const buf = [];
        for (k++; k < lines.length && !close.test(lines[k]); k++) buf.push(lines[k]);
        const lang = LANG.test(m[2]) ? m[2] : '';
        out.html += `<pre${at}${lang ? ` data-lang="${esc(lang)}"` : ''}>${esc(buf.join('\n')) || '<br>'}</pre>`;
      } else if (isTableStart(lines, k)) {
        list.close();
        const end = tableEnd(lines, k);
        out.html += tableHtml(lines.slice(k, end), at, imgSrc);
        k = end - 1;
      } else if ((m = HEADING.exec(line))) {
        list.close();
        out.html += headingHtml(m, at, imgSrc);
      } else if (HR.test(line)) {
        list.close();
        out.html += `<hr${at}>`;
      } else if (QUOTE.test(line)) {
        list.close();
        const inner = [];
        let j = k;
        for (; j < lines.length && (m = QUOTE.exec(lines[j])); j++) inner.push(m[1]);
        out.html += `<blockquote${at}>${renderLines(inner, n, imgSrc)}</blockquote>`;
        k = j - 1;
      } else if ((m = LIST.exec(line))) {
        list.add(m, n, (text, ln) => {
          const t = TASK.exec(text);
          if (!t) return `<li data-line="${ln}">${inline(text, imgSrc) || '<br>'}`;
          const on = t[1] !== ' ';
          return `<li class="task${on ? ' checked' : ''}" data-line="${ln}"><input type="checkbox" data-line="${ln}"${on ? ' checked' : ''}><span>${inline(t[2], imgSrc)}</span>`;
        });
      } else {
        list.close();
        out.html += line.trim() ? `<div${at}>${inline(line, imgSrc)}</div>` : `<div class="blank"${at}><br></div>`;
      }
    }
    list.close();
    return out.html;
  }

  /** Markdown -> 阅读视图 HTML；任务框带 data-line（原文行号），勾选时据此改写原文 */
  function render(md, imgSrc) {
    return renderLines(splitLines(md), 0, imgSrc);
  }

  /** 勾选 / 取消第 line 行的任务框，返回新的 Markdown；那一行不是任务时返回 null */
  function toggleTask(md, line, on) {
    const lines = md.replace(/\r\n?/g, '\n').split('\n');
    const m = /^(\s*(?:>\s?)*\s*(?:[-*+]|\d{1,9}[.)])\s+)\[([ xX])\](?=\s)/.exec(lines[line] ?? '');
    if (!m) return null;
    lines[line] = `${m[1]}[${on ? 'x' : ' '}]${lines[line].slice(m[0].length)}`;
    return lines.join('\n');
  }

  /* ---------- HTML -> Markdown ---------- */

  const SKIP = new Set(['SCRIPT', 'STYLE', 'TITLE', 'META', 'LINK', 'HEAD', 'TEMPLATE', 'NOSCRIPT', 'IFRAME', 'OBJECT', 'SVG']);
  const BLOCK = new Set([
    'DIV', 'P', 'H1', 'H2', 'H3', 'H4', 'H5', 'H6', 'UL', 'OL', 'LI', 'PRE', 'BLOCKQUOTE', 'SECTION', 'ARTICLE',
    'HEADER', 'FOOTER', 'MAIN', 'NAV', 'ASIDE', 'FIGURE', 'FIGCAPTION', 'TABLE', 'THEAD', 'TBODY', 'TFOOT', 'TR',
    'TD', 'TH', 'HR', 'DL', 'DT', 'DD', 'ADDRESS', 'DETAILS', 'SUMMARY', 'BODY',
  ]);

  const escText = (s) => s.replace(/[\\`*~[\]]/g, '\\$&');

  // 行首看起来像块级语法的普通文字要转义，避免下次打开变成标题/列表
  function escLineStart(line) {
    if (/^\s*(#{1,6}\s|[-+]\s)/.test(line)) return line.replace(/^(\s*)([#+-])/, '$1\\$2');
    if (/^\s*\d+[.)]\s/.test(line)) return line.replace(/^(\s*\d+)([.)])/, '$1\\$2');
    return line;
  }

  function wrap(tok, s) {
    if (!s.trim()) return s;
    const m = /^(\s*)([\s\S]*?)(\s*)$/.exec(s);
    return `${m[1]}${tok}${m[2]}${tok}${m[3]}`;
  }

  function inl(n) {
    if (n.nodeType === 3) return escText(n.nodeValue.replace(/\u00a0/g, ' ').replace(/[\r\n]+/g, ' '));
    if (n.nodeType !== 1 || SKIP.has(n.nodeName)) return '';
    const kids = () => [...n.childNodes].map(inl).join('');
    switch (n.nodeName) {
      case 'BR':
        return '\n';
      case 'B':
      case 'STRONG':
        return wrap('**', kids());
      case 'I':
      case 'EM':
        return wrap('*', kids());
      case 'S':
      case 'DEL':
      case 'STRIKE':
        return wrap('~~', kids());
      case 'CODE':
      case 'KBD':
      case 'SAMP': {
        const t = n.textContent.replace(/`/g, '').replace(/\s+/g, ' ');
        return t.trim() ? `\`${t}\`` : t;
      }
      case 'A': {
        const href = (n.getAttribute('href') || '').trim();
        const t = kids();
        if (!SAFE_URL.test(href) || /[\s()]/.test(href)) return t;
        return t === escText(href) || !t.trim() ? href : `[${t.replace(/\n/g, ' ')}](${href})`;
      }
      case 'IMG': {
        const src = n.dataset.src || '';
        if (NOTE_IMG.test(src)) return `![](${src})`;
        const remote = (n.getAttribute('src') || '').trim();
        return SAFE_URL.test(remote) && !/[\s()]/.test(remote) ? `![](${remote})` : '';
      }
      case 'SPAN': {
        const src = n.dataset?.src || '';
        if (n.classList.contains('md-esc')) {
          const t = n.textContent.replace(/\u00a0/g, ' ');
          return t ? `\\${t[0]}${escText(t.slice(1))}` : '';
        }
        const href = n.dataset?.mdHref || '';
        if (n.classList.contains('md-link') && href && !/[\s()]/.test(href)) {
          return `${n.dataset.img ? '!' : ''}[${kids().replace(/\n/g, ' ')}](${href})`;
        }
        if (!n.classList.contains('att') || !NOTE_FILE.test(src)) return kids();
        const name = n.textContent.replace(/[\u0000-\u001f\u007f]/g, '').trim() || src.split('/')[1];
        return `[${escText(name)}](${src})`;
      }
      default:
        return kids();
    }
  }

  /** 编辑器 / 粘贴内容的 DOM -> Markdown */
  function fromHtml(root) {
    const lines = [];
    let cur = null; // 当前行内容（行内节点累积）
    const flush = () => {
      if (cur === null) return;
      // contenteditable 里块末尾的 <br> 只是占位，不算新行
      for (const l of cur.replace(/\n$/, '').split('\n')) lines.push(escLineStart(l));
      cur = null;
    };
    const oneLine = (n) => [...n.childNodes].map(inl).join('').replace(/\n+/g, ' ').trim();

    // 多级列表按层缩进；Chromium 缩进（Tab）后的子列表可能直接挂在 <ul> 下，算作上一项的子项
    function list(n, indent) {
      const ol = n.nodeName === 'OL';
      let idx = ol ? Math.max(1, parseInt(n.getAttribute('start'), 10) || 1) - 1 : 0;
      let width = 2;
      for (const li of n.children) {
        if (/^(UL|OL)$/.test(li.nodeName)) {
          list(li, indent + ' '.repeat(width));
          continue;
        }
        if (li.nodeName !== 'LI') continue;
        idx++;
        const marker = ol ? `${idx}.` : '-';
        width = marker.length + 1;
        const nested = [];
        const own = [...li.childNodes]
          .filter((c) => (/^(UL|OL)$/.test(c.nodeName) ? (nested.push(c), false) : true))
          .map(inl)
          .join('')
          .replace(/\n+/g, ' ')
          .trim()
          .replace(/^\\\[([ xX])\\\](?=\s|$)/, '[$1]'); // 任务框 - [ ] 原样保留
        lines.push(`${indent}${marker} ${own}`.trimEnd());
        nested.forEach((c) => list(c, indent + ' '.repeat(width)));
      }
    }

    function block(node) {
      for (const n of node.childNodes) {
        if (n.nodeType === 3 || (n.nodeType === 1 && !BLOCK.has(n.nodeName) && !SKIP.has(n.nodeName))) {
          cur = (cur ?? '') + inl(n);
          continue;
        }
        if (n.nodeType !== 1 || SKIP.has(n.nodeName)) continue;
        flush();
        const tag = n.nodeName;
        if (/^H[1-6]$/.test(tag)) {
          lines.push(`${'#'.repeat(+tag[1])} ${oneLine(n)}`.trimEnd());
        } else if (tag === 'UL' || tag === 'OL') {
          list(n, '');
        } else if (tag === 'PRE') {
          const text = (n.innerText ?? n.textContent).replace(/\u00a0/g, ' ').replace(/\n$/, '');
          if (n.classList?.contains('md-raw')) {
            lines.push(...text.split('\n'));
            continue;
          }
          const lang = LANG.test(n.dataset?.lang || '') ? n.dataset.lang || '' : '';
          lines.push(`\`\`\`${lang}`, ...text.split('\n').map((l) => (/^```/.test(l) ? ` ${l}` : l)), '```');
        } else if (tag === 'HR') {
          lines.push('');
        } else {
          block(n);
          flush();
        }
      }
    }

    block(root);
    flush();
    while (lines.length && !lines[0].trim()) lines.shift();
    while (lines.length && !lines[lines.length - 1].trim()) lines.pop();
    return lines.join('\n');
  }

  return { toHtml, fromHtml, render, toggleTask, fileChip, NOTE_IMG, NOTE_FILE, SAFE_URL, STAMP };
})();

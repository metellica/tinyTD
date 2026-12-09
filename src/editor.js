// 笔记编辑器：主窗口（卡片 / 全屏）与独立笔记窗口共用
// 负责粘贴、拖入图片和文件、行首快捷格式、代码块、图片查看器、文件预览；何时保存由调用方决定。
const NoteEditor = (() => {
  const call = (cmd, args, opts) => window.__TAURI__.core.invoke(cmd, args, opts);
  const noteSrc = (rel) => window.__TAURI__?.core?.convertFileSrc?.(rel, 'tdnote') ?? rel;
  const IMG_EXT = { 'image/png': 'png', 'image/jpeg': 'jpg', 'image/gif': 'gif', 'image/webp': 'webp' };
  const IMAGE_MAX = 20 * 1024 * 1024; // 与后端一致；更大的图片按普通文件存
  const FILE_MAX = 50 * 1024 * 1024;
  // 点击时在应用内预览的文本类文件（无扩展名的也先按文本试）
  const TEXT_EXT =
    /^(|md|markdown|txt|text|log|out|csv|tsv|json|jsonl|yaml|yml|toml|ini|cfg|conf|env|properties|xml|html?|svg|css|scss|less|js|mjs|cjs|ts|tsx|jsx|vue|py|rb|go|rs|java|kt|swift|c|h|cc|cpp|hpp|cs|php|lua|r|sh|bash|zsh|ps1|bat|cmd|sql|diff|patch|proto|graphql|gradle|dockerfile)$/;
  const LANG = /^[\w+#.-]{0,20}$/;
  const FOLD_LINES = 10; // 超过这么多行的代码块在小窗里默认折叠
  const MONO = /font-family:[^;"']*(monospace|consolas|menlo|monaco|courier|cascadia|jetbrains|fira code|source code)/i;
  const svg = (d) =>
    `<svg class="i" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
  const ICON = {
    copy: '<rect x="8.5" y="8.5" width="11" height="11" rx="2"/><path d="M15.5 8.5V6a1.5 1.5 0 0 0-1.5-1.5H6A1.5 1.5 0 0 0 4.5 6v8A1.5 1.5 0 0 0 6 15.5h2.5"/>',
    fold: '<path d="M7 9l5-5 5 5M7 15l5 5 5-5"/>',
    open: '<path d="M14 4h6v6"/><path d="M20 4l-8 8"/><path d="M18 14v4.5a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 4 18.5v-11A1.5 1.5 0 0 1 5.5 6H10"/>',
    x: '<path d="M6 6l12 12M18 6L6 18"/>',
    prev: '<path d="M15 5l-7 7 7 7"/>',
    next: '<path d="M9 5l7 7-7 7"/>',
    folder: '<path d="M3.5 7.5A1.5 1.5 0 0 1 5 6h4l2 2h8a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z"/>',
  };

  function localTs(d = new Date()) {
    const p = (n) => String(n).padStart(2, '0');
    return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
  }

  function placeCaret(node, atEnd = false) {
    const r = document.createRange();
    r.selectNodeContents(node);
    r.collapse(!atEnd);
    const sel = getSelection();
    sel.removeAllRanges();
    sel.addRange(r);
  }

  function emptyLine() {
    const line = document.createElement('div');
    line.appendChild(document.createElement('br'));
    return line;
  }

  function placeholderLine() {
    const line = emptyLine();
    line.className = 'ph';
    line.setAttribute('placeholder', tr('notePlaceholder'));
    return line;
  }

  /* ---------- 暂停分隔「⏸ 时间」 ---------- */

  // 在顶部插入分隔和一个空行；c 记录本次插入，便于没写内容时撤掉
  function insertStamp(ed, c) {
    dropEmptyStamp(c);
    if (ed.childNodes.length === 1 && ed.firstChild.classList?.contains('ph')) ed.replaceChildren();
    c.orig = new Set(ed.childNodes);
    const h = document.createElement('h3');
    h.className = 'stamp';
    h.textContent = `⏸ ${localTs()}`;
    ed.prepend(h, placeholderLine());
    c.stamp = h;
  }

  // 分隔下面什么都没写，就把分隔撤掉
  function dropEmptyStamp(c) {
    const h = c.stamp;
    c.stamp = null;
    if (!h || !h.isConnected) return;
    const added = [];
    for (let n = h.nextSibling; n && !c.orig.has(n); n = n.nextSibling) added.push(n);
    const hasContent = (n) => n.textContent.trim() || n.nodeName === 'IMG' || n.querySelector?.('img, .att');
    if (added.some(hasContent)) return;
    [h, ...added].forEach((n) => n.remove());
    if (c.touched) c.dirty = true;
  }

  /* ---------- 图片 / 文件：粘贴、拖入、选择后复制到 notes/<编号>/，正文里只记相对路径 ---------- */

  async function imageBytes(file) {
    const ext = IMG_EXT[file.type];
    if (ext) return { ext, bytes: new Uint8Array(await file.arrayBuffer()) };
    // 其他格式（如 bmp / tiff）转成 png
    const bmp = await createImageBitmap(file);
    const canvas = document.createElement('canvas');
    canvas.width = bmp.width;
    canvas.height = bmp.height;
    canvas.getContext('2d').drawImage(bmp, 0, 0);
    const blob = await new Promise((ok) => canvas.toBlob(ok, 'image/png'));
    return { ext: 'png', bytes: new Uint8Array(await blob.arrayBuffer()) };
  }

  // 按图片显示的：位图（svg 等按普通文件存）且不太大
  const asImage = (f) => f.type.startsWith('image/') && f.type !== 'image/svg+xml' && f.size <= IMAGE_MAX;

  async function fileBytes(file) {
    if (file.size > FILE_MAX) throw '文件过大（上限 50 MB）';
    try {
      return new Uint8Array(await file.arrayBuffer());
    } catch {
      throw '不能添加空文件或文件夹'; // 拖入的文件夹读不出内容
    }
  }

  /* ---------- 代码块 ---------- */

  function caretPre(ed) {
    const sel = getSelection();
    if (!sel.rangeCount) return null;
    let n = sel.anchorNode;
    if (n && n.nodeType !== 1) n = n.parentNode;
    const pre = n?.closest?.('pre');
    return pre && ed.contains(pre) ? pre : null;
  }

  const lineCount = (pre) => pre.textContent.replace(/\n$/, '').split('\n').length;

  function setFold(pre, on) {
    pre.classList.toggle('fold', on);
    if (on) pre.dataset.more = tr('codeMore', lineCount(pre));
    else delete pre.dataset.more;
  }

  /** 载入内容后调用：小窗里把长代码块折叠起来 */
  function decorate(ed, fold) {
    if (!fold) return;
    for (const pre of ed.querySelectorAll('pre')) if (lineCount(pre) > FOLD_LINES) setFold(pre, true);
  }

  // 代码块后面没有可落笔的行时补一个空行，免得光标出不去
  function ensureLineAfter(pre) {
    if (pre.nextElementSibling) return;
    pre.after(emptyLine());
  }

  // 回车：换行并沿用上一行的缩进（代码块里的换行可能是 \n 也可能是 <br>）
  function newlineInPre(pre) {
    const r = getSelection().getRangeAt(0);
    const head = document.createRange();
    head.selectNodeContents(pre);
    head.setEnd(r.startContainer, r.startOffset);
    let text = '';
    const walk = document.createTreeWalker(head.cloneContents(), NodeFilter.SHOW_ALL);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      if (n.nodeType === 3) text += n.nodeValue;
      else if (n.nodeName === 'BR') text += '\n';
    }
    const indent = /^[ \t]*/.exec(text.split('\n').pop())[0];
    document.execCommand('insertLineBreak');
    if (indent) document.execCommand('insertText', false, indent);
  }

  // Ctrl+Enter：跳到代码块下一行
  function exitPre(pre) {
    ensureLineAfter(pre);
    placeCaret(pre.nextElementSibling);
  }

  // 粘贴的代码：在光标所在行处插入一个代码块（空行直接替换；行中间则把这一行拆开）
  function insertCode(ed, text, lang) {
    const sel = getSelection();
    const pre = document.createElement('pre');
    if (lang) pre.dataset.lang = lang;
    pre.textContent = text;
    let blk = sel.rangeCount && ed.contains(sel.anchorNode) ? sel.anchorNode : null;
    while (blk && blk.parentNode !== ed) blk = blk.parentNode;
    const empty = (n) => !n.textContent && !n.querySelector?.('img');
    if (!blk) {
      ed.appendChild(pre);
    } else if (empty(blk)) {
      blk.replaceWith(pre);
    } else if (!/^(DIV|P)$/.test(blk.nodeName)) {
      blk.after(pre); // 列表、标题、文字节点等：放在它后面，不拆
    } else {
      const r = sel.getRangeAt(0);
      r.deleteContents();
      const tail = document.createRange();
      tail.setStart(r.endContainer, r.endOffset);
      tail.setEndAfter(blk.lastChild || blk);
      const rest = tail.extractContents();
      if (empty(blk)) blk.replaceWith(pre);
      else blk.after(pre);
      if (!empty(rest)) {
        const line = document.createElement('div');
        line.append(rest);
        pre.after(line);
      }
    }
    ensureLineAfter(pre);
    placeCaret(pre.nextElementSibling);
    ed.dispatchEvent(new Event('input')); // 直接改了 DOM，没有 input 事件，手动通知保存
  }

  // 粘贴内容像代码时返回语言（可能为空串），否则返回 null
  function codeLang(cd, html, text) {
    if (!text.includes('\n')) return null;
    const vs = cd.getData('vscode-editor-data');
    if (vs) {
      try {
        const mode = JSON.parse(vs).mode || '';
        return LANG.test(mode) && mode !== 'plaintext' ? mode : '';
      } catch {
        return '';
      }
    }
    if (html) return MONO.test(html) && !/<(p|li|h[1-6]|table|pre)\b/i.test(html) ? '' : null;
    return text.split('\n').filter((l) => /^(\t| {2,})\S/.test(l)).length >= 2 ? '' : null;
  }

  async function copyText(text) {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.style.cssText = 'position:fixed;opacity:0;pointer-events:none';
      document.body.appendChild(ta);
      ta.select();
      document.execCommand('copy');
      ta.remove();
    }
  }

  // 鼠标移到代码块上时右上角浮出「复制 / 折叠」
  function codeTools(ed, { toast, fold }) {
    const bar = document.createElement('div');
    bar.className = 'code-tools keep-card';
    bar.hidden = true;
    const btn = (icon) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.innerHTML = `${svg(ICON[icon])}<span></span>`;
      bar.appendChild(b);
      return b;
    };
    const copyBtn = btn('copy');
    const foldBtn = btn('fold');
    document.body.appendChild(bar);
    let cur = null;

    const hide = () => {
      bar.hidden = true;
      cur = null;
    };
    const place = () => {
      const r = cur.getBoundingClientRect();
      const box = (ed.parentElement || ed).getBoundingClientRect();
      const top = Math.max(r.top, box.top) + 4;
      if (top + 24 > Math.min(r.bottom, box.bottom)) return void (bar.hidden = true);
      bar.hidden = false;
      bar.style.top = `${top}px`;
      bar.style.left = `${Math.min(r.right, box.right) - bar.offsetWidth - 4}px`;
    };
    const update = () => {
      copyBtn.lastChild.textContent = tr('copy');
      foldBtn.hidden = !fold || lineCount(cur) <= FOLD_LINES;
      foldBtn.lastChild.textContent = cur.classList.contains('fold') ? tr('codeUnfold') : tr('codeFold');
    };

    document.addEventListener('mouseover', (e) => {
      if (bar.contains(e.target)) return;
      const pre = e.target.closest?.('pre');
      if (!pre || !ed.contains(pre)) return hide();
      cur = pre;
      update();
      place();
    });
    document.addEventListener('scroll', hide, true);
    ed.addEventListener('input', hide);
    bar.addEventListener('mousedown', (e) => e.preventDefault());
    copyBtn.addEventListener('click', () => {
      if (!cur) return;
      copyText(cur.innerText.replace(/\n$/, '')).then(() => toast(tr('copied')));
    });
    foldBtn.addEventListener('click', () => {
      if (!cur) return;
      setFold(cur, !cur.classList.contains('fold'));
      update();
      place();
    });
  }

  /* ---------- 图片查看器：滚轮缩放、拖动、←/→ 切换、Esc 关闭 ---------- */

  const Viewer = (() => {
    let root, img, count, openBtn, prevBtn, nextBtn;
    let list = [];
    let idx = 0;
    let s = 1, tx = 0, ty = 0, fit = 1;
    let drag = null;

    const apply = () => (img.style.transform = `translate(${tx}px, ${ty}px) scale(${s})`);

    function reset() {
      const nw = img.naturalWidth;
      const nh = img.naturalHeight;
      if (!nw || !nh) return;
      const vw = root.clientWidth;
      const vh = root.clientHeight;
      fit = Math.min(1, (vw - 48) / nw, (vh - 96) / nh);
      s = fit;
      tx = (vw - nw * s) / 2;
      ty = (vh - nh * s) / 2;
      apply();
    }

    function zoomAt(px, py, next) {
      const ns = Math.min(8, Math.max(fit * 0.5, next));
      tx = px - ((px - tx) * ns) / s;
      ty = py - ((py - ty) * ns) / s;
      s = ns;
      apply();
    }

    function show(i) {
      idx = (i + list.length) % list.length;
      const it = list[idx];
      img.onload = reset;
      img.src = it.src;
      if (img.complete && img.naturalWidth) reset();
      count.textContent = list.length > 1 ? `${idx + 1} / ${list.length}` : '';
      openBtn.hidden = !it.rel;
      prevBtn.hidden = nextBtn.hidden = list.length < 2;
    }

    function close() {
      root.hidden = true;
      img.removeAttribute('src');
    }

    function build() {
      root = document.createElement('div');
      root.className = 'viewer keep-card';
      root.hidden = true;
      root.innerHTML =
        `<img class="viewer-img" alt="" draggable="false">` +
        `<button class="viewer-nav prev" data-act="prev">${svg(ICON.prev)}</button>` +
        `<button class="viewer-nav next" data-act="next">${svg(ICON.next)}</button>` +
        `<div class="viewer-bar"><span class="viewer-count"></span>` +
        `<button class="viewer-btn" data-act="open">${svg(ICON.open)}</button>` +
        `<button class="viewer-btn" data-act="close">${svg(ICON.x)}</button></div>`;
      document.body.appendChild(root);
      img = root.querySelector('img');
      count = root.querySelector('.viewer-count');
      openBtn = root.querySelector('[data-act="open"]');
      prevBtn = root.querySelector('[data-act="prev"]');
      nextBtn = root.querySelector('[data-act="next"]');

      root.addEventListener('click', (e) => {
        const act = e.target.closest?.('button')?.dataset.act;
        if (act === 'close') close();
        else if (act === 'prev') show(idx - 1);
        else if (act === 'next') show(idx + 1);
        else if (act === 'open') call('open_note_file', { rel: list[idx].rel }).catch(() => {});
      });
      root.addEventListener('wheel', (e) => {
        e.preventDefault();
        zoomAt(e.clientX, e.clientY, s * Math.exp(-e.deltaY * 0.0015));
      }, { passive: false });
      root.addEventListener('pointerdown', (e) => {
        if (e.button !== 0 || e.target.closest('button')) return;
        drag = { x: e.clientX, y: e.clientY, tx, ty, moved: false, onImg: e.target === img };
        root.setPointerCapture(e.pointerId);
      });
      root.addEventListener('pointermove', (e) => {
        if (!drag) return;
        const dx = e.clientX - drag.x;
        const dy = e.clientY - drag.y;
        if (Math.abs(dx) + Math.abs(dy) > 3) {
          drag.moved = true;
          root.classList.add('dragging');
        }
        tx = drag.tx + dx;
        ty = drag.ty + dy;
        apply();
      });
      const end = () => {
        const d = drag;
        drag = null;
        root.classList.remove('dragging');
        if (d && !d.moved && !d.onImg) close(); // 点图片外的空白处关闭
      };
      root.addEventListener('pointerup', end);
      root.addEventListener('pointercancel', () => {
        drag = null;
        root.classList.remove('dragging');
      });
      // 双击：适应窗口 ⇄ 原始大小
      img.addEventListener('dblclick', (e) => {
        if (Math.abs(s - fit) > 1e-3) reset();
        else zoomAt(e.clientX, e.clientY, fit < 1 ? 1 : fit * 2);
      });
      window.addEventListener(
        'keydown',
        (e) => {
          if (root.hidden) return;
          e.preventDefault();
          e.stopImmediatePropagation();
          if (e.key === 'Escape') close();
          else if (e.key === 'ArrowLeft') show(idx - 1);
          else if (e.key === 'ArrowRight') show(idx + 1);
          else if (e.key === '0') reset();
        },
        true,
      );
      window.addEventListener('resize', () => !root.hidden && reset());
    }

    function open(imgs, i) {
      if (!root) build();
      list = imgs.map((n) => ({ src: n.src, rel: n.dataset.src || '' }));
      openBtn.title = tr('viewerOpen');
      prevBtn.title = tr('viewerPrev');
      nextBtn.title = tr('viewerNext');
      root.querySelector('[data-act="close"]').title = tr('close');
      root.hidden = false;
      show(i);
    }

    return { open };
  })();

  /* ---------- 文本 / Markdown 文件预览：只读，Esc 关闭 ---------- */

  const TextViewer = (() => {
    let root, title, body, more, rel;

    function close() {
      root.hidden = true;
      body.replaceChildren();
    }

    function build() {
      root = document.createElement('div');
      root.className = 'viewer text-viewer keep-card';
      root.hidden = true;
      root.innerHTML =
        `<div class="text-panel"><div class="text-head"><span class="text-title"></span>` +
        `<button class="viewer-btn" data-act="reveal">${svg(ICON.folder)}</button>` +
        `<button class="viewer-btn" data-act="open">${svg(ICON.open)}</button>` +
        `<button class="viewer-btn" data-act="close">${svg(ICON.x)}</button></div>` +
        `<div class="text-body"><div class="doc-view"></div><div class="text-more" hidden></div></div></div>`;
      document.body.appendChild(root);
      title = root.querySelector('.text-title');
      body = root.querySelector('.doc-view');
      more = root.querySelector('.text-more');
      root.addEventListener('click', (e) => {
        if (e.target === root) return close(); // 点面板外的空白处关闭
        const act = e.target.closest?.('button')?.dataset.act;
        if (act === 'close') close();
        else if (act === 'open') call('open_note_file', { rel }).catch(() => {});
        else if (act === 'reveal') call('reveal_note_file', { rel }).catch(() => {});
        else if (e.target.closest('a') && (e.ctrlKey || e.metaKey)) {
          e.preventDefault();
          call('open_link', { url: e.target.closest('a').getAttribute('href') }).catch(() => {});
        } else if (e.target.closest('a')) e.preventDefault();
      });
      window.addEventListener(
        'keydown',
        (e) => {
          if (root.hidden || e.key !== 'Escape') return;
          e.preventDefault();
          e.stopImmediatePropagation();
          close();
        },
        true,
      );
    }

    function show(name, fileRel, truncated) {
      rel = fileRel;
      title.textContent = name;
      root.querySelector('[data-act="open"]').title = tr('viewerOpen');
      root.querySelector('[data-act="reveal"]').title = tr('fileReveal');
      root.querySelector('[data-act="close"]').title = tr('close');
      root.querySelector('[data-act="open"]').hidden = root.querySelector('[data-act="reveal"]').hidden = !fileRel;
      more.hidden = !truncated;
      more.textContent = tr('fileTruncated');
      root.hidden = false;
      root.querySelector('.text-body').scrollTop = 0;
    }

    function open(file, name, { text, truncated }) {
      if (!root) build();
      if (/\.(md|markdown)$/.test(file)) {
        body.className = 'doc-view note-read';
        body.innerHTML = MD.render(text, () => '');
        body.querySelectorAll('img[src=""], .att').forEach((n) => n.replaceWith(n.nodeName === 'IMG' ? n.dataset.src : n.textContent)); // 指向别处的路径在这里无效
        body.querySelectorAll('input[type="checkbox"]').forEach((n) => (n.disabled = true));
      } else {
        body.className = 'doc-view plain';
        body.textContent = text;
      }
      show(name, file, truncated);
    }

    /** 冲突时对比两个版本：- 对方（磁盘上的）/ + 我的 */
    function diff(name, ops) {
      if (!root) build();
      body.className = 'doc-view plain diff';
      body.replaceChildren(
        ...ops.map(([t, s]) => {
          const line = document.createElement('div');
          line.className = t === '-' ? 'del' : t === '+' ? 'add' : 'same';
          line.textContent = `${t} ${s}`;
          return line;
        }),
      );
      show(name, '', false);
    }

    return { open, diff };
  })();

  /** 按行对比（最长公共子序列）；太大时不细比，整段列出 */
  function diffLines(a, b) {
    const x = a.replace(/\n+$/, '').split('\n');
    const y = b.replace(/\n+$/, '').split('\n');
    if (x.length * y.length > 4e6) return [...x.map((s) => ['-', s]), ...y.map((s) => ['+', s])];
    const w = y.length + 1;
    const dp = new Uint32Array((x.length + 1) * w);
    for (let i = x.length - 1; i >= 0; i--) {
      for (let j = y.length - 1; j >= 0; j--) {
        dp[i * w + j] = x[i] === y[j] ? dp[(i + 1) * w + j + 1] + 1 : Math.max(dp[(i + 1) * w + j], dp[i * w + j + 1]);
      }
    }
    const ops = [];
    let i = 0;
    let j = 0;
    while (i < x.length && j < y.length) {
      if (x[i] === y[j]) ops.push([' ', x[i++]]), j++;
      else if (dp[(i + 1) * w + j] >= dp[i * w + j + 1]) ops.push(['-', x[i++]]);
      else ops.push(['+', y[j++]]);
    }
    while (i < x.length) ops.push(['-', x[i++]]);
    while (j < y.length) ops.push(['+', y[j++]]);
    return ops;
  }

  /** 点击笔记里的文件：文本类在应用内预览，其他交给系统程序；reveal 时在文件夹中定位 */
  async function openFile(chip, reveal, toast) {
    const rel = chip.dataset.src;
    try {
      if (reveal) return void (await call('reveal_note_file', { rel }));
      if (TEXT_EXT.test(chip.dataset.ext || '')) {
        try {
          return TextViewer.open(rel, chip.textContent, await call('read_note_text', { rel }));
        } catch (e) {
          if (String(e) !== '不是文本文件') throw e;
        }
      }
      if (!(await call('open_note_file', { rel }))) toast(tr('fileRevealed'));
    } catch (e) {
      toast(tErr(e), true);
    }
  }

  /* ---------- 行首快捷格式 ---------- */

  // 行首输入 - / 1. / # 再按空格：列表或标题；``` 再按空格或回车：代码块
  function autoFormat(e, ed) {
    const sel = getSelection();
    if (!sel.rangeCount || !sel.isCollapsed) return;
    const r = sel.getRangeAt(0);
    let blk = r.startContainer;
    while (blk && blk !== ed && !(blk.parentNode === ed && /^(DIV|P)$/.test(blk.nodeName))) blk = blk.parentNode;
    if (!blk || blk === ed) return;
    const head = document.createRange();
    head.setStart(blk, 0);
    head.setEnd(r.startContainer, r.startOffset);
    const s = head.toString();
    const code = /^```([\w+#.-]{0,20})$/.exec(s);
    let cmd;
    let val;
    if (code) [cmd, val] = ['formatBlock', 'pre'];
    else if (e.key !== ' ') return;
    else if (/^[-*+]$/.test(s)) cmd = 'insertUnorderedList';
    else if (/^1[.)]$/.test(s)) cmd = 'insertOrderedList';
    else if (/^#{1,3}$/.test(s)) [cmd, val] = ['formatBlock', `h${s.length}`];
    else return;
    e.preventDefault();
    sel.removeAllRanges();
    sel.addRange(head);
    document.execCommand('delete');
    document.execCommand(cmd, false, val);
    if (!code) return;
    const pre = caretPre(ed);
    if (!pre) return;
    if (code[1]) pre.dataset.lang = code[1];
    ensureLineAfter(pre);
  }

  /**
   * 给编辑器挂上交互。hooks：
   * - session()：当前编辑会话（无则返回 null，编辑器不响应）
   * - ensureKey(session)：确保有笔记编号并返回它（插入图片 / 文件时才需要）
   * - changed()：内容变了（调用方负责保存）
   * - toast(msg, isErr)
   * - fold：长代码块是否折叠（小窗用）
   * 返回 { pickFiles }：弹出选择文件对话框，选中的文件插在光标处
   */
  function attach(ed, { session, ensureKey, changed, toast, fold = false }) {
    document.execCommand('defaultParagraphSeparator', false, 'div');

    // 记住编辑器里最后的光标，点「添加文件」按钮后文件仍插在那里
    let lastRange = null;
    document.addEventListener('selectionchange', () => {
      const sel = getSelection();
      if (sel.rangeCount && ed.contains(sel.anchorNode)) lastRange = sel.getRangeAt(0).cloneRange();
    });

    /** 把图片 / 文件存进笔记目录，在光标处插入：图片显示图片，其他显示为文件卡片 */
    async function insertFiles(files) {
      const s = session();
      if (!s || !files.length) return;
      const sel = getSelection();
      let range = sel.rangeCount && ed.contains(sel.anchorNode) ? sel.getRangeAt(0).cloneRange() : null;
      if (!range && lastRange && ed.contains(lastRange.startContainer)) range = lastRange;
      let html = '';
      try {
        const key = await ensureKey(s);
        for (const f of files) {
          let img = null;
          if (asImage(f)) img = await imageBytes(f).catch(() => null); // 解不开的图片（如 heic）按普通文件存
          if (img) {
            const rel = await call('save_note_image', img.bytes, { headers: { 'x-note-key': key, 'x-ext': img.ext } });
            html += `<img src="${noteSrc(rel)}" data-src="${rel}" alt="">`;
          } else {
            const bytes = await fileBytes(f);
            const headers = { 'x-note-key': key, 'x-name': encodeURIComponent(f.name || 'file') };
            const rel = await call('save_note_file', bytes, { headers });
            html += `${MD.fileChip(rel, f.name || rel.split('/')[1])}&nbsp;`;
          }
        }
      } catch (e) {
        toast(tErr(e), true);
      }
      if (!html || session() !== s) return;
      ed.focus();
      if (!range) {
        placeCaret(ed, true);
        range = sel.getRangeAt(0);
      }
      // 不用 insertHTML：Chromium 在行首、行尾、列表项里会把不可编辑的文件卡片挪出这一行甚至丢掉
      const tpl = document.createElement('template');
      tpl.innerHTML = html;
      const last = tpl.content.lastChild;
      // 落在代码块或另一个文件卡片里时，改为插在它后面
      const host = range.startContainer.nodeType === 1 ? range.startContainer : range.startContainer.parentElement;
      const outer = host?.closest('pre, .att');
      if (outer && ed.contains(outer)) {
        range.setStartAfter(outer);
        range.collapse(true);
      }
      range.deleteContents();
      range.insertNode(tpl.content);
      const after = document.createRange();
      after.setStartAfter(last);
      after.collapse(true);
      sel.removeAllRanges();
      sel.addRange(after);
      ed.dispatchEvent(new Event('input')); // 直接改了 DOM，没有 input 事件，手动通知保存
    }

    /** 弹出系统的选择文件对话框，选中的文件插在光标处 */
    function pickFiles() {
      if (!session()) return;
      const input = document.createElement('input');
      input.type = 'file';
      input.multiple = true;
      input.addEventListener('change', () => insertFiles([...input.files]));
      input.click();
    }

    ed.addEventListener('input', () => {
      if (!session()) return;
      ed.querySelectorAll('.ph').forEach((n) => n.classList.remove('ph'));
      changed();
    });

    ed.addEventListener('keydown', (e) => {
      if (e.isComposing) return;
      const plain = !e.ctrlKey && !e.metaKey && !e.altKey;
      const pre = caretPre(ed);
      if (pre) {
        if (pre.classList.contains('fold')) setFold(pre, false);
        if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
          e.preventDefault();
          exitPre(pre);
        } else if (e.key === 'Enter' && plain && !e.shiftKey) {
          e.preventDefault();
          newlineInPre(pre);
        } else if (e.key === 'Tab' && plain) {
          e.preventDefault();
          if (!e.shiftKey) document.execCommand('insertText', false, '    ');
        }
        return;
      }
      if (e.key === 'Tab' && plain) {
        // 列表里 Tab / Shift+Tab：缩进成子项 / 退回上一级
        const n = getSelection().anchorNode;
        const li = (n?.nodeType === 1 ? n : n?.parentElement)?.closest?.('li');
        if (li && ed.contains(li)) {
          e.preventDefault();
          document.execCommand(e.shiftKey ? 'outdent' : 'indent');
          return;
        }
      }
      if ((e.key === ' ' || e.key === 'Enter') && plain && !e.shiftKey) autoFormat(e, ed);
    });

    ed.addEventListener('paste', (e) => {
      const cd = e.clipboardData;
      if (!cd) return;
      e.preventDefault();
      const files = [...cd.items].filter((i) => i.kind === 'file').map((i) => i.getAsFile()).filter(Boolean);
      if (files.length) return void insertFiles(files);
      const text = cd.getData('text/plain').replace(/\r\n?/g, '\n');
      // 代码块里：原样粘贴纯文本，保留缩进
      if (caretPre(ed)) return void document.execCommand('insertText', false, text);
      const html = cd.getData('text/html');
      const lang = codeLang(cd, html, text.replace(/\n+$/, ''));
      if (lang !== null) return void insertCode(ed, text.replace(/\n+$/, ''), lang);
      if (!html) return void document.execCommand('insertText', false, text);
      // 网页 / 文档里复制来的内容：只保留笔记支持的格式
      const doc = new DOMParser().parseFromString(html, 'text/html');
      let out = MD.toHtml(MD.fromHtml(doc.body), noteSrc);
      const single = /^<div>([\s\S]*)<\/div>$/.exec(out);
      if (single && !single[1].includes('<div>')) out = single[1]; // 单行内容就地插入，不另起一行
      document.execCommand('insertHTML', false, out);
    });

    ed.addEventListener('dragover', (e) => {
      if (e.dataTransfer.types.includes('Files')) e.preventDefault();
    });
    ed.addEventListener('drop', (e) => {
      const files = [...e.dataTransfer.files];
      if (!files.length) return;
      e.preventDefault();
      e.stopPropagation();
      const r = document.caretRangeFromPoint?.(e.clientX, e.clientY);
      if (r && ed.contains(r.startContainer)) {
        const sel = getSelection();
        sel.removeAllRanges();
        sel.addRange(r);
      }
      insertFiles(files);
    });

    ed.addEventListener('click', (e) => {
      if (e.target.nodeName === 'IMG') {
        const imgs = [...ed.querySelectorAll('img')];
        return void Viewer.open(imgs, imgs.indexOf(e.target));
      }
      const chip = e.target.closest?.('.att');
      if (chip && ed.contains(chip)) {
        // 光标放到卡片后面，免得卡片被选中、接着粘贴或输入时把它替换掉
        const after = document.createRange();
        after.setStartAfter(chip);
        after.collapse(true);
        getSelection().removeAllRanges();
        getSelection().addRange(after);
        return void openFile(chip, e.shiftKey, toast);
      }
      const a = e.target.closest?.('a');
      if (!a) return;
      e.preventDefault();
      if (e.ctrlKey || e.metaKey) call('open_link', { url: a.getAttribute('href') }).catch((err) => toast(tErr(err), true));
    });
    ed.addEventListener('mouseover', (e) => {
      const chip = e.target.closest?.('.att');
      if (chip) chip.title = `${chip.textContent}\n${tr('fileTip')}`;
      const a = e.target.closest?.('a');
      if (a) a.title = a.getAttribute('href');
    });

    // 点进折叠的代码块，或光标在里面开始按键：展开（程序放置光标时不展开）
    ed.addEventListener('mousedown', (e) => {
      const pre = e.target.closest?.('pre.fold');
      if (pre) setFold(pre, false);
    });

    codeTools(ed, { toast, fold });
    return { pickFiles };
  }

  /* ---------- 阅读视图：渲染后的 Markdown，双击 / E 进入编辑 ---------- */

  const PENCIL = '<path d="M4 20h4L19 9a2.8 2.8 0 0 0-4-4L4 16z"/><path d="M13.5 6.5l4 4"/>';

  /** 显示一篇笔记；没有内容时给出「写笔记」入口。fold：长代码块折叠（小窗） */
  function renderRead(el, md, fold) {
    if (md.trim()) {
      el.innerHTML = MD.render(md, noteSrc);
      if (fold) for (const pre of el.querySelectorAll('pre')) if (lineCount(pre) > FOLD_LINES) setFold(pre, true);
      return;
    }
    el.innerHTML =
      `<div class="read-empty"><span></span>` +
      `<button type="button" class="read-write" data-act="write">${svg(PENCIL)}<span></span></button></div>`;
    el.querySelector('.read-empty > span').textContent = tr('noteEmptyRead');
    el.querySelector('.read-write > span').textContent = tr('writeNote');
  }

  /**
   * 给阅读视图挂上交互：点图片看大图、点文件打开、点链接直接打开、勾任务框、双击进入编辑。
   * hooks：toast(msg, isErr)；toggle(line, on, input)：勾选了第 line 行的任务框；edit(line)：进入编辑（line 为双击处的原文行号）
   */
  function reader(el, { toast, toggle, edit }) {
    el.addEventListener('click', (e) => {
      const t = e.target;
      if (t.matches?.('input[type="checkbox"][data-line]')) return void toggle(+t.dataset.line, t.checked, t);
      if (t.nodeName === 'IMG') {
        const imgs = [...el.querySelectorAll('img')];
        return void Viewer.open(imgs, imgs.indexOf(t));
      }
      const chip = t.closest?.('.att');
      if (chip) return void openFile(chip, e.shiftKey, toast);
      const href = t.closest?.('a')?.getAttribute('href') || t.closest?.('.md-link')?.dataset.mdHref;
      if (href) {
        e.preventDefault();
        if (MD.SAFE_URL.test(href)) call('open_link', { url: href }).catch((err) => toast(tErr(err), true));
        return;
      }
      const pre = t.closest?.('pre.fold');
      if (pre) return void setFold(pre, false);
      if (t.closest?.('[data-act="write"]')) edit(null);
    });
    el.addEventListener('dblclick', (e) => {
      if (e.target.closest?.('img, .att, a, .md-link, input, pre, .read-empty')) return;
      const line = e.target.closest?.('[data-line]')?.dataset.line;
      edit(line == null ? null : +line);
    });
    el.addEventListener('mouseover', (e) => {
      const chip = e.target.closest?.('.att');
      if (chip) chip.title = `${chip.textContent}\n${tr('fileTip')}`;
      const a = e.target.closest?.('a, .md-link');
      if (a) a.title = a.getAttribute('href') || a.dataset.mdHref || '';
    });
    codeTools(el, { toast, fold: true });
  }

  /** 进入编辑时把光标放到阅读视图里双击的那一行（按原文行号对应） */
  function caretToLine(ed, line) {
    let hit = null;
    if (line != null) {
      for (const n of ed.querySelectorAll('[data-line]')) if (+n.dataset.line <= line) hit = n;
    }
    if (hit) placeCaret(hit, !/^(PRE|UL|OL)$/.test(hit.nodeName));
    else placeCaret(ed.firstChild || ed);
  }

  /** 看 / 改两种状态：box 上的 class 决定显示阅读视图还是编辑器 */
  function setMode(box, mode) {
    box.classList.toggle('reading', mode === 'read');
    box.classList.toggle('editing', mode !== 'read');
  }

  /* ---------- 冲突：保存时发现笔记在打开之后被别处改过 ---------- */

  const CONFLICT = '笔记已被其他地方修改'; // 与后端 NOTE_CONFLICT 一致
  const isConflict = (e) => String(e) === CONFLICT;

  /** 「都保留」：对方的版本在前，我的版本接在「⇄ 我的版本 时间」分隔后面 */
  function mergeBoth(theirs, mine) {
    if (!theirs.trim()) return mine;
    if (!mine.trim() || theirs.trim() === mine.trim()) return theirs;
    return `${theirs.trimEnd()}\n### ⇄ ${tr('conflictMineHead')} ${localTs()}\n${mine.trim()}`;
  }

  /** 笔记上方的提示条：kind 为 'conflict'（冲突，给出处理方式）、'locked'（已在独立窗口打开）或 null */
  function bar(el, kind, onAct) {
    el.hidden = !kind;
    el.className = kind ? `note-bar ${kind}` : 'note-bar';
    if (!kind) return void el.replaceChildren();
    const acts = kind === 'conflict' ? ['diff', 'theirs', 'mine', 'both'] : ['go'];
    const label = { diff: 'conflictDiff', theirs: 'conflictTheirs', mine: 'conflictMine', both: 'conflictBoth', go: 'noteLockedGo' };
    const msg = document.createElement('span');
    msg.className = 'note-bar-msg';
    msg.textContent = tr(kind === 'conflict' ? 'conflictMsg' : 'noteLocked');
    el.replaceChildren(
      msg,
      ...acts.map((a) => {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = a === 'both' || a === 'go' ? 'primary' : '';
        b.textContent = tr(label[a]);
        b.addEventListener('mousedown', (e) => e.preventDefault()); // 不抢走编辑器里的光标
        b.addEventListener('click', () => onAct(a));
        return b;
      }),
    );
  }

  return {
    attach,
    decorate,
    noteSrc,
    placeCaret,
    placeholderLine,
    insertStamp,
    dropEmptyStamp,
    copyText,
    renderRead,
    reader,
    caretToLine,
    setMode,
    isConflict,
    mergeBoth,
    bar,
    diffLines,
    showDiff: (theirs, mine) => TextViewer.diff(tr('diffTitle'), diffLines(theirs, mine)),
    openChip: (chip, toast) => openFile(chip, false, toast),
    viewImages: (imgs, i) => Viewer.open(imgs, i),
    PENCIL,
    localTs,
  };
})();

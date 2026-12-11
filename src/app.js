// tinyTD 前端 · 无框架原生 JS
const invoke = window.__TAURI__?.core?.invoke;

const FILTER_KEY = 'tinytd.filter';
const state = {
  tab: 'todo', // 'todo' | 'done' | 'record'
  tasks: [],
  done: [],
  records: [],
  filter: localStorage.getItem(FILTER_KEY) || '', // 只看某个 +项目；'' 为全部
  loaded: false,
  confirmKey: '',
  confirmTimer: 0,
};

let dragFrom = -1;
let dragGroup = ''; // 拖动任务所在的分组：只允许在同组内排序
let flipNext = false; // 下一次渲染播放位移动画（仅用于切换状态，任务 id 不变）
const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)');

// 'doing' 进行中 | 'paused' 已暂停 | 'todo' 普通待办；也是列表自上而下的分组顺序
const GROUPS = ['doing', 'paused', 'todo'];
const statusOf = (t) => (t.doing ? 'doing' : t.spent != null ? 'paused' : 'todo');
// 按行号操作时一并带上创建时间 + 文本，文件被 agent 改过、行序变了时后端据此找回同一个任务
const ident = (t) => ({ id: t.id, created: t.created, text: t.text });
const listOf = (scope) => (scope === 'todo' ? state.tasks : scope === 'done' ? state.done : state.records);

const $ = (id) => document.getElementById(id);
const els = {
  tabTodo: $('tab-todo'),
  tabDone: $('tab-done'),
  tabRecord: $('tab-record'),
  countTodo: $('count-todo'),
  countDone: $('count-done'),
  countRecord: $('count-record'),
  clear: $('btn-clear'),
  add: $('input-add'),
  projects: $('projects'),
  projBar: $('proj-bar'),
  projMore: $('btn-proj-more'),
  projMenu: $('proj-menu'),
  projFind: $('proj-find'),
  projItems: $('proj-items'),
  list: $('list'),
  stats: $('stats'),
  dir: $('btn-dir'),
  toast: $('toast'),
  settingsBtn: $('btn-settings'),
  settings: $('settings'),
  settingsClose: $('btn-settings-close'),
  setClose: $('set-close'),
  setTheme: $('set-theme'),
  setLang: $('set-lang'),
  setFont: $('set-font'),
  fieldFontCustom: $('field-font-custom'),
  setFontCustom: $('set-font-custom'),
  setFontSize: $('set-font-size'),
  fontSizeVal: $('font-size-val'),
  setHotkey: $('set-hotkey'),
  hotkeyReset: $('btn-hotkey-reset'),
  setAutoNote: $('set-auto-note'),
  setMcp: $('set-mcp'),
  mcpHost: $('mcp-host'),
  mcpPort: $('mcp-port'),
  mcpKey: $('mcp-key'),
  mcpKeyShow: $('btn-mcp-key-show'),
  mcpKeyCopy: $('btn-mcp-key-copy'),
  mcpKeyReset: $('btn-mcp-key-reset'),
  mcpAllow: $('mcp-allow'),
  mcpDot: $('mcp-dot'),
  mcpStatus: $('mcp-status'),
  mcpUrlCopy: $('btn-mcp-url-copy'),
  mcpConfigCopy: $('btn-mcp-config-copy'),
  noteBox: $('note-box'),
  noteBar: $('note-bar'),
  noteRead: $('note-read'),
  noteEditor: $('note-editor'),
  splitHandle: $('split-handle'),
  pane: $('pane'),
  paneScroll: $('pane-scroll'),
  paneTitle: $('pane-title'),
  paneMeta: $('pane-meta'),
  paneOutline: $('pane-outline'),
  paneHint: $('pane-hint'),
  paneEdit: $('btn-pane-edit'),
  paneOutlineBtn: $('btn-pane-outline'),
  paneAttach: $('btn-pane-attach'),
  panePop: $('btn-pane-pop'),
  paneBack: $('btn-pane-back'),
  paneClose: $('btn-pane-close'),
  paneEmpty: $('pane-empty'),
  layoutBtn: $('btn-layout'),
};

/* ---------- 工具 ---------- */

const ICONS = {
  grip: '<circle cx="9" cy="6" r="1.6"/><circle cx="15" cy="6" r="1.6"/><circle cx="9" cy="12" r="1.6"/><circle cx="15" cy="12" r="1.6"/><circle cx="9" cy="18" r="1.6"/><circle cx="15" cy="18" r="1.6"/>',
  x: '<path d="M6 6l12 12M18 6L6 18"/>',
  undo: '<path d="M9 14L4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>',
  check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
  notes: '<path d="M6 7h12M6 12h12M6 17h7"/>',
  expand: '<path d="M14 4h6v6M10 20H4v-6M20 4l-6.5 6.5M4 20l6.5-6.5"/>',
  collapse: '<path d="M6 15l6-6 6 6"/>',
  clip: '<path d="M20 11.5l-7.8 7.8a5 5 0 0 1-7.1-7.1l8.5-8.5a3.3 3.3 0 0 1 4.7 4.7l-8.5 8.5a1.7 1.7 0 0 1-2.4-2.4l7.8-7.8"/>',
  popout: '<path d="M14 4h6v6"/><path d="M20 4l-8 8"/><path d="M18 14v4.5a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 4 18.5v-11A1.5 1.5 0 0 1 5.5 6H10"/>',
  inbox: '<path d="M3 13h5l1.5 3h5L16 13h5"/><path d="M5.5 5h13L21 13v5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18v-5z"/>',
  archive: '<rect x="3" y="4" width="18" height="5" rx="1.5"/><path d="M5 9v9.5A1.5 1.5 0 0 0 6.5 20h11a1.5 1.5 0 0 0 1.5-1.5V9"/><path d="M10 13h4"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M5.3 18.7l1.4-1.4M17.3 6.7l1.4-1.4"/>',
  eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="2.8"/>',
  eyeOff: '<path d="M4 4l16 16"/><path d="M10.2 5.7A9 9 0 0 1 12 5.5c6 0 9.5 6.5 9.5 6.5a16 16 0 0 1-2.9 3.6M6.5 7.3C3.9 9 2.5 12 2.5 12S6 18.5 12 18.5a8.6 8.6 0 0 0 4.4-1.2"/><path d="M10 10a2.8 2.8 0 0 0 4 4"/>',
  refresh: '<path d="M19.5 10.5A7.5 7.5 0 0 0 6 7.2L4.5 9"/><path d="M4.5 4.5V9H9"/><path d="M4.5 13.5A7.5 7.5 0 0 0 18 16.8l1.5-1.8"/><path d="M19.5 19.5V15H15"/>',
  pencil: NoteEditor.PENCIL,
  outline: '<path d="M9 6h11M9 12h11M9 18h11"/><path d="M4.5 6h.01M4.5 12h.01M4.5 18h.01"/>',
  split: '<rect x="3" y="4.5" width="18" height="15" rx="2.5"/><path d="M10 4.5v15"/>',
};

function icon(name) {
  const filled = name === 'grip';
  const attrs = filled
    ? 'fill="currentColor" stroke="none"'
    : 'fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"';
  const tpl = document.createElement('template');
  tpl.innerHTML = `<svg class="i" viewBox="0 0 24 24" ${attrs}>${ICONS[name]}</svg>`;
  return tpl.content.firstChild;
}

function emptyEl(iconName, msg) {
  const empty = document.createElement('div');
  empty.className = 'empty';
  const span = document.createElement('span');
  span.textContent = msg;
  empty.append(icon(iconName), span);
  return empty;
}

function fmt(ts) {
  if (!ts) return '';
  const [d, t] = ts.split('T');
  const [y, m, day] = d.split('-').map(Number);
  if (!y || !m || !day) return ts;
  const now = new Date();
  const sameDate = (a) => a.getFullYear() === y && a.getMonth() + 1 === m && a.getDate() === day;
  let label;
  if (sameDate(now)) {
    label = tr('today');
  } else {
    const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
    label = sameDate(yesterday)
      ? tr('yesterday')
      : y === now.getFullYear()
        ? `${m}-${String(day).padStart(2, '0')}`
        : `${y}-${String(m).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
  }
  return t ? `${label} ${t}` : label;
}

function parseTs(ts) {
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(ts || '');
  return m ? new Date(+m[1], m[2] - 1, +m[3], +m[4], +m[5]) : null;
}

function durText(ms) {
  const mins = Math.floor(ms / 60000);
  if (!(mins >= 1)) return '';
  return tr('dur', Math.floor(mins / 1440), Math.floor((mins % 1440) / 60), mins % 60);
}

function doingLabel(started, spent) {
  const s = parseTs(started);
  if (!s) return tr('doingNow');
  const total = (spent || 0) * 60000 + (Date.now() - s);
  return `${tr('doingNow')} · ${durText(total) || tr('doingJust')}`;
}

function metaLine(t, withCompleted) {
  const parts = [];
  if (withCompleted && t.completed) parts.push(`${tr('completedAt')} ${fmt(t.completed)}`);
  if (withCompleted && t.spent) parts.push(`${tr('took')} ${durText(t.spent * 60000)}`);
  if (t.created) parts.push(`${tr('createdAt')} ${fmt(t.created)}`);
  if (t.modified) parts.push(`${tr('modifiedAt')} ${fmt(t.modified)}`);
  return parts.join(' · ');
}

/* ---------- +项目 ---------- */

// 与后端 projects_of 一致：以 + 开头、紧跟一个字母（含中文）的词
const isProjectWord = (w) => /^\+\p{Alphabetic}/u.test(w);
const inFilter = (list) => (state.filter ? list.filter((t) => t.projects.includes(state.filter)) : list);

function allProjects() {
  const set = new Set();
  for (const t of state.tasks) t.projects.forEach((p) => set.add(p));
  for (const t of state.done) t.projects.forEach((p) => set.add(p));
  for (const t of state.records) t.projects.forEach((p) => set.add(p));
  return [...set].sort((a, b) => a.localeCompare(b, currentLang === 'en' ? 'en' : 'zh-CN'));
}

// 列表里显示的标题：去掉 +项目 标记（改为在下方小字显示）；只有标记时原样显示
function displayText(t) {
  if (!t.projects.length) return t.text;
  const words = t.text.split(/\s+/).filter((w) => !(w.startsWith('+') && t.projects.includes(w.slice(1))));
  return words.join(' ') || t.text;
}

function setFilter(p) {
  if (state.filter === p) return;
  closeCard();
  state.filter = p;
  try {
    localStorage.setItem(FILTER_KEY, p);
  } catch {}
  resetClear();
  render();
}

// 筛选条：有 +项目 时才出现
function renderProjects(projects) {
  const bar = els.projects;
  els.projBar.hidden = projects.length === 0;
  bar.replaceChildren();
  els.add.placeholder = state.tab === 'record'
    ? tr('addRecordPlaceholder')
    : state.filter ? tr('addToProject', state.filter) : tr('addPlaceholder');
  els.clear.title = state.filter ? tr('clearTitleProject', state.filter) : tr('clearTitle');
  if (els.projBar.hidden) return closeProjMenu(false);
  const source = listOf(state.tab);
  const chip = (value, label, n) => {
    const b = document.createElement('button');
    b.className = state.filter === value ? 'chip active' : 'chip';
    const name = document.createElement('span');
    name.textContent = label;
    b.appendChild(name);
    if (n) {
      const c = document.createElement('span');
      c.className = 'count';
      c.textContent = n;
      b.appendChild(c);
    }
    b.addEventListener('click', () => setFilter(value));
    return b;
  };
  bar.appendChild(chip('', tr('allProjects'), 0));
  for (const p of projects) bar.appendChild(chip(p, `+${p}`, source.filter((t) => t.projects.includes(p)).length));
  updateProjOverflow();
  // 选中的项目滚进可见区，并避开两端渐隐
  const a = bar.querySelector('.active');
  if (a) {
    const r = a.getBoundingClientRect();
    const br = bar.getBoundingClientRect();
    const pad = bar.classList.contains('fade-l') || bar.classList.contains('fade-r') ? 28 : 0;
    if (r.left < br.left + pad) bar.scrollLeft -= br.left + pad - r.left;
    else if (r.right > br.right - pad) bar.scrollLeft += r.right - (br.right - pad);
  }
  if (!els.projMenu.hidden) renderProjMenu();
}

// 竖向滚轮横向滚动筛选条
els.projects.addEventListener('wheel', (e) => {
  if (!e.deltaY || e.deltaX) return;
  e.preventDefault();
  els.projects.scrollLeft += e.deltaY;
}, { passive: false });

// 放不下时：两端渐隐提示还有，末尾出现下拉按钮（下拉开着时按钮保留，好再点一下收起）
function updateProjOverflow() {
  const bar = els.projects;
  const over = bar.scrollWidth > bar.clientWidth + 1;
  els.projMore.hidden = !over && els.projMenu.hidden;
  bar.classList.toggle('fade-l', over && bar.scrollLeft > 1);
  bar.classList.toggle('fade-r', over && bar.scrollLeft + bar.clientWidth < bar.scrollWidth - 1);
}
els.projects.addEventListener('scroll', updateProjOverflow, { passive: true });
new ResizeObserver(updateProjOverflow).observe(els.projects);

/* 全部项目下拉：项目多、窗口窄时一眼看全，可搜索、可键盘选 */
let projHl = 0;
let projShown = []; // 下拉里当前列出的项目值（'' 为全部）
const PROJ_FIND_MIN = 7; // 项目数达到这么多才显示搜索框

function renderProjMenu() {
  const projects = allProjects();
  const source = listOf(state.tab);
  els.projFind.hidden = projects.length < PROJ_FIND_MIN;
  const q = els.projFind.hidden ? '' : els.projFind.value.trim().replace(/^\+/, '').toLowerCase();
  projShown = (q ? [] : ['']).concat(projects.filter((p) => p.toLowerCase().includes(q)));
  projHl = Math.min(Math.max(projHl, 0), projShown.length - 1);
  els.projItems.replaceChildren();
  if (!projShown.length) {
    const none = document.createElement('div');
    none.className = 'proj-none';
    none.textContent = tr('noProjectMatch');
    els.projItems.appendChild(none);
    return;
  }
  projShown.forEach((p, i) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.tabIndex = -1;
    b.setAttribute('role', 'option');
    b.setAttribute('aria-selected', String(state.filter === p));
    b.className = 'proj-item' + (state.filter === p ? ' active' : '') + (i === projHl ? ' hl' : '');
    b.innerHTML = state.filter === p
      ? '<svg class="tick" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>'
      : '<span class="tick"></span>';
    const name = document.createElement('span');
    name.className = 'name';
    name.textContent = p ? `+${p}` : tr('allProjects');
    name.title = name.textContent;
    b.appendChild(name);
    const n = p ? source.filter((t) => t.projects.includes(p)).length : source.length;
    if (n) {
      const c = document.createElement('span');
      c.className = 'count';
      c.textContent = n;
      b.appendChild(c);
    }
    b.addEventListener('mousemove', () => i !== projHl && setProjHl(i, false));
    b.addEventListener('click', () => pickProj(p));
    els.projItems.appendChild(b);
  });
}

function setProjHl(i, scroll = true) {
  projHl = i;
  const items = els.projItems.querySelectorAll('.proj-item');
  items.forEach((b, j) => b.classList.toggle('hl', j === i));
  if (scroll) items[i]?.scrollIntoView({ block: 'nearest' });
}

function openProjMenu() {
  els.projFind.value = '';
  projHl = 0;
  els.projMenu.hidden = false;
  els.projMore.setAttribute('aria-expanded', 'true');
  renderProjMenu();
  setProjHl(Math.max(0, projShown.indexOf(state.filter)));
  (els.projFind.hidden ? els.projItems : els.projFind).focus();
}

function closeProjMenu(refocus = true) {
  if (els.projMenu.hidden) return;
  const hadFocus = els.projMenu.contains(document.activeElement);
  els.projMenu.hidden = true;
  els.projMore.setAttribute('aria-expanded', 'false');
  updateProjOverflow();
  if (refocus && hadFocus) (els.projMore.hidden ? els.list : els.projMore).focus();
}

function pickProj(p) {
  closeProjMenu();
  setFilter(p);
}

els.projMore.addEventListener('click', () => (els.projMenu.hidden ? openProjMenu() : closeProjMenu()));
els.projFind.addEventListener('input', () => {
  projHl = 0;
  renderProjMenu();
});
// 下拉里的按键自己处理，不让它们落到列表 / 笔记的全局快捷键上
els.projMenu.addEventListener('keydown', (e) => {
  e.stopPropagation();
  if (e.isComposing) return;
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    if (projShown.length) setProjHl((projHl + (e.key === 'ArrowDown' ? 1 : -1) + projShown.length) % projShown.length);
  } else if (e.key === 'Enter') {
    e.preventDefault();
    if (projShown.length) pickProj(projShown[projHl]);
  } else if (e.key === 'Escape') {
    e.preventDefault();
    closeProjMenu();
  } else if (e.key === 'Tab') {
    closeProjMenu(false);
  }
});
// 点下拉以外的地方收起
document.addEventListener('mousedown', (e) => {
  if (!els.projMenu.hidden && !els.projMenu.contains(e.target) && !els.projMore.contains(e.target)) closeProjMenu(false);
}, true);

// 任务下方小字里的 +项目：点击只看该项目（当前筛选的项目不重复显示）
function projectTags(t) {
  const ps = t.projects.filter((p) => p !== state.filter);
  if (!ps.length) return null;
  const wrap = document.createElement('span');
  wrap.className = 'projs';
  for (const p of ps) {
    const tag = document.createElement('span');
    tag.className = 'proj';
    tag.textContent = `+${p}`;
    tag.title = tr('filterProject');
    tag.addEventListener('click', (e) => {
      e.stopPropagation();
      setFilter(p);
    });
    wrap.appendChild(tag);
  }
  return wrap;
}

let toastTimer = 0;
function toast(msg, isErr = false) {
  els.toast.textContent = msg;
  els.toast.classList.toggle('err', isErr);
  els.toast.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (els.toast.hidden = true), 2400);
}

async function refresh() {
  const [tasks, done, records] = await Promise.all([invoke('list_tasks'), invoke('list_done'), invoke('list_records')]);
  state.tasks = tasks;
  state.done = done;
  state.records = records;
  state.loaded = true;
  reconcileCard();
  render();
}

async function tryRun(fn, okMsg) {
  try {
    await noteQueue; // 先让笔记保存 / 改名落盘，避免行号错位
    const r = await fn();
    await refresh();
    if (okMsg) toast(okMsg);
    return r;
  } catch (e) {
    toast(tErr(e), true);
    return null;
  }
}

/* ---------- 渲染 ---------- */

function render() {
  applyLayout();
  // 重画列表时保住「记一句」输入框里的光标
  const a = document.activeElement;
  const jotCaret = a?.classList?.contains('jot') ? a.selectionStart : null;
  rendering = true;
  try {
    renderList();
  } finally {
    rendering = false;
  }
  if (jotCaret != null) {
    const input = els.list.querySelector('.jot');
    input?.focus();
    input?.setSelectionRange(jotCaret, jotCaret);
  }
  renderPane();
}

function renderList() {
  const before = flipNext ? rowTops() : null;
  flipNext = false;
  const projects = allProjects();
  // 该项目的任务都没了：回到全部（数据加载前不判断）
  if (state.loaded && state.filter && !projects.includes(state.filter)) {
    state.filter = '';
    try {
      localStorage.removeItem(FILTER_KEY);
    } catch {}
  }
  renderProjects(projects);
  const tasks = inFilter(state.tasks);
  const done = inFilter(state.done);
  const records = inFilter(state.records);
  const groups = Object.fromEntries(GROUPS.map((g) => [g, []]));
  for (const t of tasks) groups[statusOf(t)].push(t);
  els.countTodo.textContent = tasks.length;
  els.countDone.textContent = done.length;
  els.countRecord.textContent = records.length;
  els.tabRecord.classList.toggle('fresh', state.records.some((r) => fresh.has(r.note)));
  els.clear.hidden = state.tab !== 'done';
  els.stats.textContent = tr('stats', tasks.length, done.length, groups.doing.length, groups.paused.length);
  els.list.replaceChildren();
  const items = state.tab === 'todo' ? tasks : state.tab === 'done' ? done : records;
  if (items.length === 0) {
    const f = state.filter;
    els.list.appendChild(state.tab === 'todo'
      ? emptyEl('sun', f ? tr('emptyTodoProject', f) : tr('emptyTodo'))
      : state.tab === 'done'
        ? emptyEl('inbox', f ? tr('emptyDoneProject', f) : tr('emptyDone'))
        : emptyEl('archive', f ? tr('emptyRecordProject', f) : tr('emptyRecord')));
    return;
  }
  if (state.tab === 'done') {
    for (const t of items) els.list.appendChild(renderDone(t));
    return;
  }
  if (state.tab === 'record') {
    // 新的在前
    for (let i = items.length - 1; i >= 0; i--) els.list.appendChild(renderRecord(items[i]));
    return;
  }
  // 按 进行中 / 已暂停 / 待办 分组显示；文件里的行序不变，回到待办时自然回到原位
  let first = true;
  for (const g of GROUPS) {
    if (!groups[g].length) continue;
    if (!first) {
      const sep = document.createElement('div');
      sep.className = 'group-sep';
      els.list.appendChild(sep);
    }
    first = false;
    for (const t of groups[g]) els.list.appendChild(renderTask(t));
  }
  if (before) playFlip(before);
}

function rowTops() {
  const tops = new Map();
  for (const r of els.list.querySelectorAll('.row')) tops.set(r.dataset.id, r.getBoundingClientRect().top);
  return tops;
}

function playFlip(before) {
  if (reduceMotion.matches) return;
  for (const r of els.list.querySelectorAll('.row')) {
    const prev = before.get(r.dataset.id);
    if (prev === undefined) continue;
    const dy = prev - r.getBoundingClientRect().top;
    if (Math.abs(dy) < 1) continue;
    r.animate([{ transform: `translateY(${dy}px)` }, { transform: 'none' }], {
      duration: 320,
      easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)',
    });
  }
}

function actionBtn(title, iconName) {
  const btn = document.createElement('button');
  btn.className = 'icon-btn act';
  btn.title = title;
  btn.appendChild(icon(iconName));
  return btn;
}

function deleteBtn(scope, t) {
  const btn = actionBtn(tr('del'), 'x');
  btn.classList.add('danger');
  const key = `del:${scope}:${t.id}`;
  btn.addEventListener('click', () => {
    if (state.confirmKey === key) {
      clearTimeout(state.confirmTimer);
      state.confirmKey = '';
      closeCardOf(scope, t);
      const run = scope === 'todo'
        ? () => invoke('remove_task', ident(t))
        : scope === 'done'
          ? () => invoke('delete_done', ident(t))
          : () => invoke('delete_record', { uid: t.uid });
      tryRun(run, tr('deleted'));
    } else {
      state.confirmKey = key;
      clearTimeout(state.confirmTimer);
      btn.textContent = tr('confirm');
      btn.classList.add('confirm');
      state.confirmTimer = setTimeout(() => {
        state.confirmKey = '';
        btn.replaceChildren(icon('x'));
        btn.classList.remove('confirm');
      }, 2200);
    }
  });
  return btn;
}

// 移到归档：笔记和文件跟着走，ID 不变（链接照样能用）
function archiveBtn(scope, t) {
  const btn = actionBtn(tr('archiveTitle'), 'archive');
  btn.addEventListener('click', () => {
    closeCardOf(scope, t);
    tryRun(() => invoke('archive_task', { scope, ...ident(t) }), tr('archived'));
  });
  return btn;
}

function metaEl(t, withCompleted) {
  const meta = document.createElement('div');
  meta.className = 'meta';
  const parts = [];
  const projs = projectTags(t);
  if (projs) parts.push(projs);
  const status = withCompleted ? 'todo' : statusOf(t);
  if (status !== 'todo') {
    const tag = document.createElement('span');
    if (status === 'doing') {
      tag.className = 'doing-tag';
      tag.dataset.started = t.doing;
      tag.dataset.spent = t.spent || 0;
      tag.textContent = doingLabel(t.doing, t.spent);
    } else {
      tag.className = 'paused-tag';
      const total = durText(t.spent * 60000);
      tag.textContent = total ? `${tr('pausedNow')} · ${tr('spentTotal')} ${total}` : tr('pausedNow');
    }
    parts.push(tag);
  }
  const line = metaLine(t, withCompleted);
  if (line) parts.push(line);
  const recs = recordsTag(t);
  if (recs) parts.push(recs);
  parts.forEach((p, i) => meta.append(i ? ' · ' : '', p));
  if (t.uid) meta.append(' ', uidTag(t));
  return meta;
}

// 任务有关联的归档：显示条数，点击打开最新的一条
function recordsTag(t) {
  const recs = state.records.filter((r) => r.tasks.includes(t.uid));
  if (!recs.length) return null;
  const tag = document.createElement('span');
  tag.className = 'proj rec-ref';
  tag.title = tr('linkedRecords', recs.length);
  tag.append(icon('archive'), String(recs.length));
  tag.addEventListener('click', (e) => {
    e.stopPropagation();
    openTaskByUid(recs[recs.length - 1].uid);
  });
  return tag;
}

// 归档的小字：+标签、关联的任务（点击打开）、时间
function recordMeta(t) {
  const meta = document.createElement('div');
  meta.className = 'meta';
  const parts = [];
  const projs = projectTags(t);
  if (projs) parts.push(projs);
  if (t.tasks.length) {
    const wrap = document.createElement('span');
    wrap.className = 'projs';
    for (const uid of t.tasks) {
      // 关联的任务可能已被移到归档（ID 不变）
      const task = state.tasks.find((x) => x.uid === uid) || state.done.find((x) => x.uid === uid)
        || state.records.find((x) => x.uid === uid);
      const ref = document.createElement('span');
      ref.className = task ? 'proj task-ref' : 'task-ref gone';
      const label = task ? displayText(task) : `#${uid}`;
      ref.textContent = label.length > 24 ? `${label.slice(0, 24)}…` : label;
      ref.title = task ? `${tr('linkedTask')} · ${task.text}` : tr('taskGone');
      if (task) {
        ref.addEventListener('click', (e) => {
          e.stopPropagation();
          openTaskByUid(uid);
        });
      }
      wrap.appendChild(ref);
    }
    parts.push(wrap);
  }
  const line = metaLine(t, false);
  if (line) parts.push(line);
  parts.forEach((p, i) => meta.append(i ? ' · ' : '', p));
  if (t.uid) meta.append(' ', uidTag(t));
  return meta;
}

// 任务 ID：悬停 / 展开时显示；单击复制 tinytd:ID，Shift+单击连标题一起复制（发给 agent 用）
function uidTag(t) {
  const tag = document.createElement('span');
  tag.className = 'uid';
  tag.textContent = `#${t.uid}`;
  tag.title = tr('copyId');
  tag.addEventListener('click', (e) => {
    e.stopPropagation();
    const ref = `tinytd:${t.uid}`;
    copyAndToast(e.shiftKey ? `${ref} ${t.text}` : ref, tr('idCopied', ref));
  });
  return tag;
}

// 有笔记的任务：标题右侧一个淡灰小标记；agent 改过还没看的笔记标记变成强调色并带圆点。
// 窄窗口时，悬停标记预览笔记开头（宽窗口时右边就是笔记，不用预览）
function noteMark(t) {
  const mark = document.createElement('span');
  mark.className = fresh.has(t.note) ? 'note-mark fresh' : 'note-mark';
  mark.title = tr(fresh.has(t.note) ? 'noteFresh' : 'hasNote');
  mark.appendChild(icon('notes'));
  if (wide) return mark;
  mark.addEventListener('mouseenter', () => {
    clearTimeout(peekTimer);
    peekTimer = setTimeout(() => showPeek(mark, t), 350);
  });
  mark.addEventListener('mouseleave', hidePeek);
  return mark;
}

// 窄窗口时：标题下方一行笔记摘要
function noteSum(t) {
  const sum = document.createElement('div');
  sum.className = 'note-sum';
  sum.textContent = t.note_summary;
  return sum;
}

// 单击条目（圆圈、把手、行尾按钮、记一句的输入框以外）：打开笔记（宽窗口在右边，窄窗口铺满窗口）
function onRowClick(row, scope, t) {
  row.addEventListener('click', (e) => {
    if (e.composedPath().some((n) => n.matches?.('.check, .handle, .act, .proj, .uid, .jot, .task-ref'))) return;
    openCard(scope, t, { focus: 'none' });
  });
}

const CIRCLE_TITLE = { todo: 'circleTodo', doing: 'circleDoing', paused: 'circlePaused' };

function renderTask(t) {
  const status = statusOf(t);
  const row = document.createElement('div');
  row.className = ['row', status === 'todo' ? '' : status, isCardOf('todo', t) ? 'selected' : ''].filter(Boolean).join(' ');
  row.dataset.id = t.id;

  if (status === 'doing') {
    const bar = document.createElement('span');
    bar.className = 'doing-bar';
    row.appendChild(bar);
  }

  const handle = document.createElement('span');
  handle.className = 'handle';
  handle.appendChild(icon('grip'));
  handle.title = tr('dragTitle');
  handle.addEventListener('mousedown', () => (row.draggable = true));
  handle.addEventListener('mouseup', () => (row.draggable = false));
  row.appendChild(handle);

  // 圆圈：单击 开始 → 暂停 → 继续 …；Shift+单击 完成
  const circle = document.createElement('button');
  circle.className = 'check';
  circle.title = tr(CIRCLE_TITLE[status]);
  circle.addEventListener('click', (e) => {
    if (row.classList.contains('completing')) return;
    if (e.shiftKey) {
      closeCardOf('todo', t);
      circle.classList.add('checked');
      row.classList.add('completing');
      setTimeout(() => tryRun(() => invoke('complete_task', ident(t))), 160);
      return;
    }
    flipNext = true;
    const next = status === 'doing' ? 'paused' : 'doing';
    tryRun(() => invoke('set_status', { ...ident(t), status: next })).then(() => {
      flipNext = false;
      autoOpenCard(t, status, next);
    });
  });
  row.appendChild(circle);

  const body = document.createElement('div');
  body.className = 'body';
  const text = document.createElement('div');
  text.className = 'text';
  text.textContent = displayText(t);
  text.title = tr('clickOpen');
  body.appendChild(text);
  body.appendChild(metaEl(t, false));
  if (!wide && t.has_note && t.note_summary) body.appendChild(noteSum(t));
  if (jot?.uid === t.uid) body.appendChild(jotInput(t));
  row.appendChild(body);

  if (t.has_note) row.appendChild(noteMark(t));
  row.appendChild(archiveBtn('todo', t));
  row.appendChild(deleteBtn('todo', t));
  onRowClick(row, 'todo', t);

  row.addEventListener('dragstart', (e) => {
    dragFrom = t.id;
    dragGroup = status;
    row.classList.add('dragging');
    e.dataTransfer.effectAllowed = 'move';
    try { e.dataTransfer.setData('text/plain', String(t.id)); } catch {}
  });
  row.addEventListener('dragend', () => {
    row.draggable = false;
    row.classList.remove('dragging');
    clearMarks();
    dragFrom = -1;
  });
  const sameGroup = () => dragFrom >= 0 && dragGroup === status;
  row.addEventListener('dragover', (e) => {
    if (!sameGroup()) return clearMarks();
    e.preventDefault();
    const r = row.getBoundingClientRect();
    markDrop(row, e.clientY < r.top + r.height / 2);
  });
  row.addEventListener('drop', (e) => {
    if (!sameGroup()) return;
    e.preventDefault();
    e.stopPropagation();
    const r = row.getBoundingClientRect();
    const before = e.clientY < r.top + r.height / 2;
    clearMarks();
    move(dragFrom, before ? t.id : t.id + 1);
  });
  return row;
}

function renderDone(t) {
  const row = document.createElement('div');
  row.className = isCardOf('done', t) ? 'row selected' : 'row';
  row.dataset.id = t.id;

  const mark = document.createElement('span');
  mark.className = 'done-mark';
  mark.appendChild(icon('check'));
  row.appendChild(mark);

  const body = document.createElement('div');
  body.className = 'body';
  const text = document.createElement('div');
  text.className = 'text done';
  text.textContent = displayText(t);
  text.title = tr('clickNote');
  body.appendChild(text);
  body.appendChild(metaEl(t, true));
  if (!wide && t.has_note && t.note_summary) body.appendChild(noteSum(t));
  row.appendChild(body);

  if (t.has_note) row.appendChild(noteMark(t));
  const restore = actionBtn(tr('restoreTitle'), 'undo');
  restore.addEventListener('click', () => {
    closeCardOf('done', t);
    tryRun(() => invoke('restore_task', ident(t)), tr('restored'));
  });
  row.appendChild(restore);
  row.appendChild(archiveBtn('done', t));
  row.appendChild(deleteBtn('done', t));
  onRowClick(row, 'done', t);
  return row;
}

// 归档：总结、结论、决策，正文就是它的笔记；agent 新写或改过、还没看的带强调色标记
function renderRecord(t) {
  const row = document.createElement('div');
  row.className = isCardOf('record', t) ? 'row selected' : 'row';
  row.dataset.id = t.id;

  const mark = document.createElement('span');
  mark.className = 'done-mark';
  mark.appendChild(icon('archive'));
  row.appendChild(mark);

  const body = document.createElement('div');
  body.className = 'body';
  const text = document.createElement('div');
  text.className = 'text';
  text.textContent = displayText(t);
  text.title = tr('clickOpen');
  body.appendChild(text);
  body.appendChild(recordMeta(t));
  if (!wide && t.note_summary) body.appendChild(noteSum(t));
  row.appendChild(body);

  if (t.has_note && fresh.has(t.note)) row.appendChild(noteMark(t));
  row.appendChild(deleteBtn('record', t));
  onRowClick(row, 'record', t);
  return row;
}

/* ---------- 拖拽排序 ---------- */

function markDrop(row, before) {
  clearMarks();
  row.classList.add(before ? 'drop-before' : 'drop-after');
}

function clearMarks() {
  els.list
    .querySelectorAll('.drop-before,.drop-after')
    .forEach((n) => n.classList.remove('drop-before', 'drop-after'));
}

function move(from, to) {
  dragFrom = -1;
  if (from === to || from + 1 === to) return; // 原地不动
  const t = state.tasks[from];
  if (!t) return;
  tryRun(() => invoke('move_task', { from, to, created: t.created, text: t.text }));
}

// 拖到列表空白处 = 移到末尾（仅普通待办；行与分隔线上的事件由行自己处理）
const onBlank = (e) => dragFrom >= 0 && dragGroup === 'todo' && !e.target.closest('.row, .group-sep');
els.list.addEventListener('dragover', (e) => {
  if (onBlank(e)) e.preventDefault();
});
els.list.addEventListener('drop', (e) => {
  if (!onBlank(e)) return;
  e.preventDefault();
  clearMarks();
  move(dragFrom, state.tasks.length);
});

// 按住 Shift 时，悬停的圆圈预览「完成」
const setShift = (on) => document.documentElement.classList.toggle('shift', on);
window.addEventListener('keydown', (e) => e.key === 'Shift' && setShift(true));
window.addEventListener('keyup', (e) => e.key === 'Shift' && setShift(false));
window.addEventListener('blur', () => setShift(false));
els.list.addEventListener('mousemove', (e) => setShift(e.shiftKey));

/* ---------- 顶部与页脚 ---------- */

function setTab(tab) {
  if (state.tab !== tab) closeCard();
  state.tab = tab;
  els.tabTodo.classList.toggle('active', tab === 'todo');
  els.tabDone.classList.toggle('active', tab === 'done');
  els.tabRecord.classList.toggle('active', tab === 'record');
  render();
}

els.tabTodo.addEventListener('click', () => setTab('todo'));
els.tabDone.addEventListener('click', () => setTab('done'));
els.tabRecord.addEventListener('click', () => setTab('record'));

els.add.addEventListener('keydown', (e) => {
  if (e.key === 'Enter') {
    let value = els.add.value.trim();
    if (!value) return;
    // 筛选某个项目时，没写 +项目 的新任务自动归到该项目
    const typed = value.split(/\s+/).filter(isProjectWord).map((w) => w.slice(1));
    const f = state.filter;
    if (f && !typed.length) value += ` +${f}`;
    if (state.tab === 'record') {
      // 归档页：新建一条归档，打开它的笔记写正文
      tryRun(() => invoke('add_record', { text: value })).then(async (r) => {
        if (!r) return;
        els.add.value = '';
        await openCard('record', r, { focus: 'none' });
        if (isCardOf('record', r)) setNoteMode('edit');
      });
      return;
    }
    tryRun(() => invoke('add_task', { text: value })).then((r) => {
      if (!r) return;
      els.add.value = '';
      if (f && typed.length && !typed.includes(f)) toast(tr('addedTo', typed[0]));
    });
  } else if (e.key === 'Escape') {
    els.add.value = '';
  }
});

let clearArmed = false;
let clearTimer = 0;
function resetClear() {
  clearArmed = false;
  clearTimeout(clearTimer);
  els.clear.textContent = tr('clear');
  els.clear.classList.remove('confirm');
}
els.clear.addEventListener('click', () => {
  const f = state.filter;
  if (inFilter(state.done).length === 0) return;
  if (!clearArmed) {
    clearArmed = true;
    els.clear.textContent = f ? tr('clearConfirmProject', f) : tr('clearConfirm');
    els.clear.classList.add('confirm');
    clearTimer = setTimeout(resetClear, 2600);
  } else {
    resetClear();
    tryRun(() => invoke('clear_done', { project: f || null }), f ? tr('clearedProject', f) : tr('clearedDone'));
  }
});

els.dir.addEventListener('click', () => {
  invoke('open_data_dir').catch((e) => toast(tErr(e), true));
});

/* ---------- 笔记 ---------- */

// 单击任务打开它的笔记，窗口大小不变：宽窗口时在右栏，窄窗口时盖住列表（← / Esc 回到列表）。
// 笔记有内容时先显示阅读视图（完整渲染），双击 / E / ✎ 进入编辑。
// 暂停任务时不打开笔记：任务下方出现一行「停在哪？」，回车后带着时间记到笔记最前面。

const { noteSrc, placeCaret } = NoteEditor;
const NOTE_WIN_KEY = 'tinytd.noteWin'; // 独立笔记窗口上次的尺寸

let card = null; // 正在看的笔记（宽窗口在右栏，窄窗口铺满窗口）
let cardOpening = false;
let pickNoteFiles = () => {}; // 「添加文件」：编辑器挂好后才有
let noteQueue = Promise.resolve(); // 笔记保存、改名等按顺序执行
let wide = false; // 窗口够宽：左边列表、右边笔记；否则笔记打开时盖住列表
let jot = null; // { uid, text }：暂停后在任务下方记一句
let rendering = false;
const fresh = new Set(); // agent 改过、还没看过的笔记编号（只在内存里，重启清空）

const sameTask = (a, b) => a.created === b.created && a.text === b.text;
const isCardOf = (scope, t) => !!card && card.scope === scope && card.id === t.id;
// 不在输入时的键盘焦点：列表；窄窗口笔记盖住列表时放在笔记上（方向键、翻页滚动笔记）
const focusBase = () => (wide || !card ? els.list : els.paneScroll).focus({ preventScroll: true });

// 按 id 找任务；行序变了（排序、删除）就按创建时间 + 文本找回
function findTask(scope, ref) {
  const list = listOf(scope);
  const t = list[ref.id];
  if (t && sameTask(t, ref)) return t;
  return list.find((x) => sameTask(x, ref)) || (ref.key && list.find((x) => x.note === ref.key)) || null;
}

// 标题里按 Enter：去写笔记
function noteFromTitle() {
  if (!card) return;
  if (card.mode !== 'edit') return void setNoteMode('edit');
  els.noteEditor.focus();
  placeCaret(els.noteEditor.firstChild || els.noteEditor);
}

function commitTitle() {
  const c = card;
  if (!c || c.scope === 'done' || c.titleDraft == null) return;
  const value = c.titleDraft.trim();
  c.titleDraft = null;
  if (!value || value === c.text) return;
  const old = c.text;
  c.text = value; // 之后申请笔记编号时按新标题核对
  noteQueue = noteQueue
    .then(() => (c.scope === 'record'
      ? invoke('rename_record', { uid: c.uid, text: value })
      : invoke('update_task', { id: c.id, created: c.created, orig: old, text: value })))
    .then(refresh)
    .catch((e) => {
      c.text = old;
      toast(tErr(e), true);
      refresh().catch(() => {});
    });
}

/* 笔记的两种显示：阅读视图（完整渲染）与编辑器，都从 card.md 生成 */

function paintRead(c) {
  NoteEditor.renderRead(els.noteRead, c.md, false);
  syncModeUi();
}

function fillEditor(c) {
  const ed = els.noteEditor;
  if (c.md.trim()) ed.innerHTML = MD.toHtml(c.md, noteSrc);
  else ed.replaceChildren(NoteEditor.placeholderLine());
}

function loadNote(c) {
  fillEditor(c);
  NoteEditor.setMode(els.noteBox, c.mode);
  paintRead(c);
}

/** 阅读 ⇄ 编辑。line：从阅读视图双击进来时，光标放到原文的这一行 */
function setNoteMode(mode, { line = null } = {}) {
  const c = card;
  if (!c) return;
  if (mode === 'edit' && c.locked) return void invoke('focus_note_window', { key: c.key, stamp: false }).catch(() => {});
  if (mode === 'read' && c.conflict) return void toast(tr('conflictFirst'), true);
  if (c.mode === mode) {
    if (mode === 'edit') els.noteEditor.focus();
    return;
  }
  c.mode = mode;
  if (mode === 'edit') {
    if (!c.dirty) fillEditor(c);
    NoteEditor.setMode(els.noteBox, 'edit');
    els.noteEditor.focus();
    NoteEditor.caretToLine(els.noteEditor, line);
    syncModeUi();
    return;
  }
  NoteEditor.dropEmptyStamp(c);
  if (c.dirty) saveNote(c, false);
  NoteEditor.setMode(els.noteBox, 'read');
  paintRead(c);
  focusBase();
}

/** 笔记底部的按钮、提示文字、提示条、大纲跟着当前状态走 */
function syncModeUi() {
  const c = card;
  const reading = !c || c.mode === 'read';
  els.paneEdit.replaceChildren(icon(reading ? 'pencil' : 'eye'));
  els.paneEdit.title = tr(reading ? 'editNote' : 'doneEdit');
  els.paneEdit.disabled = els.paneAttach.disabled = !!c?.locked;
  els.paneHint.textContent = tr(reading ? 'readHint' : 'noteHint');
  NoteEditor.bar(els.noteBar, c?.conflict ? 'conflict' : c?.locked ? 'locked' : null, onBarAct);
  renderOutline();
}

/** 打开任务的笔记（宽窗口在右栏，窄窗口铺满窗口）。focus：'title' | 'note' | 'none'；stamp：在笔记顶部插入「⏸ 时间」并把光标放在其下 */
async function openCard(scope, t, { focus = 'note', stamp = false } = {}) {
  if (isCardOf(scope, t)) {
    if (stamp) {
      if (card.locked) return void invoke('focus_note_window', { key: card.key, stamp: true }).catch(() => {});
      setNoteMode('edit');
      if (card.mode === 'edit') NoteEditor.insertStamp(els.noteEditor, card);
    }
    focusCard(focus, stamp);
    return;
  }
  if (cardOpening) return;
  cardOpening = true;
  try {
    closeCard(true);
    applyLayout(); // 窄窗口：先切到笔记，内容随后载入
    await noteQueue; // 等上一篇保存完、列表刷新完
    t = findTask(scope, t);
    if (!t) return;
    // 这篇笔记已在独立窗口打开：右栏只读显示，编辑去独立窗口，免得两处同时编辑互相覆盖
    const locked = t.note ? await invoke('note_window_open', { key: t.note }).catch(() => false) : false;
    if (locked && stamp) invoke('focus_note_window', { key: t.note, stamp: true }).catch(() => {});
    let doc = { content: '', version: '' };
    if (t.note) {
      try {
        doc = await invoke('read_note', { key: t.note });
      } catch (e) {
        toast(tErr(e), true);
        return;
      }
    }
    card = {
      scope,
      id: t.id,
      uid: t.uid,
      created: t.created,
      text: t.text,
      key: t.note || null,
      md: doc.content,
      version: doc.version,
      mode: stamp && !locked ? 'edit' : 'read',
      dirty: false,
      touched: false,
      conflict: false,
      locked,
      stamp: null,
      orig: null,
      timer: 0,
      titleDraft: null,
    };
    latestOnly = false;
    fresh.delete(card.key);
    loadNote(card);
    if (stamp && card.mode === 'edit') NoteEditor.insertStamp(els.noteEditor, card);
    render();
    els.list.querySelector('.row.selected')?.scrollIntoView({ block: 'nearest' });
    els.paneScroll.scrollTop = 0;
    focusCard(focus, stamp);
  } finally {
    cardOpening = false;
    if (!card) render(); // 没能打开：回到列表或右栏的空状态
  }
}

function focusCard(focus, stamp) {
  const ed = els.noteEditor;
  if (focus === 'title' && !els.paneTitle.readOnly) {
    els.paneTitle.focus();
    els.paneTitle.setSelectionRange(els.paneTitle.value.length, els.paneTitle.value.length);
  } else if (focus === 'note' && card.mode === 'edit') {
    ed.focus();
    placeCaret(stamp && card.stamp ? card.stamp.nextSibling : ed.firstChild || ed);
  } else {
    focusBase();
  }
}

function scheduleNoteSave(c) {
  clearTimeout(c.timer);
  c.timer = setTimeout(() => saveNote(c, false), 800);
}

/**
 * 保存笔记；第一次有内容时才申请笔记编号。prune：清理正文不再引用的图片和文件。
 * 带着打开 / 上次保存时的版本：笔记在此之后被 agent 改过就不写入，提示冲突（已收起则两个版本都保留）
 */
function saveNote(c, prune) {
  clearTimeout(c.timer);
  if (c.conflict || c.merged) return noteQueue; // 冲突还没处理 / 已按「都保留」合并：先不保存
  if (!c.dirty && !(prune && c.touched && c.key)) return noteQueue;
  if (c.dirty && card !== c) return noteQueue; // 编辑器已不属于这篇，读出来的不是它的内容
  const md = c.dirty ? MD.fromHtml(els.noteEditor) : c.md;
  c.dirty = false;
  c.md = md;
  noteQueue = noteQueue.then(async () => {
    if (c.merged) return; // 排在前面的保存冲突后已合并（用的是最新内容），这次不必再写
    try {
      if (!c.key) {
        if (!md.trim()) return;
        c.key = await invoke('note_key', { scope: c.scope, id: c.id, created: c.created, text: c.text });
      }
      c.version = await invoke('write_note', { key: c.key, content: md, prune, base: c.version ?? null });
    } catch (e) {
      if (NoteEditor.isConflict(e)) return onConflict(c);
      c.dirty = true;
      toast(`${tr('noteSaveFailed')}：${tErr(e)}`, true);
    }
  });
  return noteQueue;
}

// 保存时发现冲突：还开着就让用户选怎么处理；已收起就两个版本都保留，不丢任何内容
async function onConflict(c) {
  if (card === c) {
    c.conflict = true;
    c.dirty = true;
    if (c.mode !== 'edit') {
      c.mode = 'edit';
      NoteEditor.setMode(els.noteBox, 'edit');
    }
    syncModeUi();
    return;
  }
  await mergeClosed(c);
}

/** 已收起时的冲突：对方的版本 + 我最新的内容（c.md）都保留；之后还排着的这篇的保存都作废 */
async function mergeClosed(c) {
  if (c.merged) return;
  c.merged = true;
  try {
    const theirs = await invoke('read_note', { key: c.key });
    const content = NoteEditor.mergeBoth(theirs.content, c.md);
    c.version = await invoke('write_note', { key: c.key, content, prune: true, base: theirs.version });
    toast(tr('conflictMerged'));
    await refresh();
  } catch (e) {
    toast(tErr(e), true);
  }
}

// 收起时冲突还没处理：记下编辑器里最新的内容，排队按「都保留」合并
function mergeOnClose(c) {
  clearTimeout(c.timer);
  c.md = MD.fromHtml(els.noteEditor);
  c.conflict = c.dirty = false;
  noteQueue = noteQueue.then(() => mergeClosed(c));
}

/** 提示条上的按钮：处理冲突（diff / theirs / mine / both），或切到打开着这篇笔记的独立窗口（go） */
function onBarAct(act) {
  const c = card;
  if (!c) return;
  if (act === 'go') return void invoke('focus_note_window', { key: c.key, stamp: false }).catch(() => {});
  if (!c.conflict) return;
  const mine = MD.fromHtml(els.noteEditor);
  noteQueue = noteQueue.then(async () => {
    try {
      const theirs = await invoke('read_note', { key: c.key });
      if (act === 'diff') return NoteEditor.showDiff(theirs.content, mine);
      const content = act === 'theirs' ? theirs.content : act === 'mine' ? mine : NoteEditor.mergeBoth(theirs.content, mine);
      c.version = act === 'theirs' ? theirs.version : await invoke('write_note', { key: c.key, content, prune: false, base: theirs.version });
      c.conflict = false;
      c.dirty = false;
      c.md = content;
      c.stamp = c.orig = null;
      if (card !== c) return;
      if (act !== 'mine') {
        fillEditor(c);
        els.noteEditor.focus();
        placeCaret(els.noteEditor, act === 'both');
      }
      paintRead(c);
      toast(tr('conflictResolved'));
    } catch (e) {
      toast(NoteEditor.isConflict(e) ? tr('conflictAgain') : tErr(e), true);
    }
  });
}

/** 阅读视图里勾选任务框：直接改写原文那一行并保存 */
function toggleTaskBox(line, on, input) {
  const c = card;
  const md = c && !c.locked && !c.conflict && c.key ? MD.toggleTask(c.md, line, on) : null;
  if (md == null) {
    input.checked = !on;
    return;
  }
  input.closest('li')?.classList.toggle('checked', on);
  noteQueue = noteQueue.then(async () => {
    try {
      c.version = await invoke('write_note', { key: c.key, content: md, prune: false, base: c.version });
      c.md = md;
      c.touched = true;
      if (card === c && !c.dirty) fillEditor(c);
    } catch (e) {
      input.checked = !on;
      input.closest('li')?.classList.toggle('checked', !on);
      if (!NoteEditor.isConflict(e)) return void toast(tErr(e), true);
      await reloadCardNote(c, true);
      toast(tr('conflictReloaded'));
    }
  });
}

/** 关掉笔记并保存（宽窗口时右栏回到空状态，窄窗口时回到列表）。quiet：紧接着要打开另一篇，先不重画 */
function closeCard(quiet = false) {
  const c = card;
  if (!c) return;
  commitTitle();
  if (c.mode === 'edit') NoteEditor.dropEmptyStamp(c);
  if (c.conflict) mergeOnClose(c); // 冲突还没处理：两个版本都保留
  else saveNote(c, true);
  card = null;
  if (els.pane.contains(document.activeElement)) els.list.focus({ preventScroll: true });
  els.noteEditor.replaceChildren();
  els.noteRead.replaceChildren();
  NoteEditor.bar(els.noteBar, null);
  if (!quiet) render();
  // 刷新以更新「有笔记」小标记和摘要
  if (c.touched) noteQueue = noteQueue.then(refresh).catch(() => {});
}

function closeCardOf(scope, t) {
  if (isCardOf(scope, t)) closeCard();
}

async function openNoteWindow(key, title) {
  let size = null;
  try {
    size = JSON.parse(localStorage.getItem(NOTE_WIN_KEY));
  } catch {}
  await invoke('open_note_window', { key, title, width: size?.w || 760, height: size?.h || 640 });
}

/** 在独立窗口打开当前笔记（可调大小，适合长代码、截图）。
 *  窄窗口时笔记随即关掉、回到列表；宽窗口时右栏保持选中，改为只读，编辑去独立窗口 */
function popOutCard() {
  const c = card;
  if (!c) return;
  if (c.conflict) return void toast(tr('conflictFirst'), true);
  const keep = wide;
  if (keep) {
    commitTitle();
    if (c.mode === 'edit') NoteEditor.dropEmptyStamp(c);
    saveNote(c, true);
  } else {
    closeCard();
  }
  fresh.delete(c.key);
  // 整个过程排进 noteQueue：窗口建好、列表拿到笔记编号之前，openCard 会等着；新窗口读到的也是最后一次保存的内容
  noteQueue = noteQueue.then(async () => {
    try {
      c.key = c.key || (await invoke('note_key', { scope: c.scope, id: c.id, created: c.created, text: c.text }));
      await openNoteWindow(c.key, c.text);
      if (keep && card === c) {
        c.locked = true;
        c.mode = 'read';
        NoteEditor.setMode(els.noteBox, 'read');
        paintRead(c);
      }
    } catch (e) {
      toast(tErr(e), true);
    }
    await refresh().catch(() => {});
  });
}

/* ---------- 暂停时记一句：任务下方一行输入框，回车记到笔记最前面 ---------- */

function jotInput(t) {
  const input = document.createElement('input');
  input.className = 'jot';
  input.maxLength = 2000;
  input.spellcheck = false;
  input.placeholder = tr('jotPlaceholder');
  input.value = jot.text;
  input.addEventListener('input', () => jot && (jot.text = input.value));
  input.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.isComposing) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      submitJot();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      endJot();
    }
  });
  // 点别处：写了就记下，没写就什么都不留。切到别的程序时不算（回来还能接着写）；
  // 这里不动列表，等这次点击结束后再重画，免得点到的行被换掉、点击落空
  input.addEventListener('blur', () => {
    if (rendering || jot?.uid !== t.uid || !document.hasFocus()) return;
    input.readOnly = true;
    submitJot(false);
  });
  return input;
}

// 鼠标按着时推迟到松开（点击处理完）之后再执行；拖动时等拖完
let pointerDown = false;
const afterUp = [];
const flushAfterUp = () => afterUp.splice(0).forEach((fn) => setTimeout(fn, 0));
document.addEventListener('pointerdown', () => (pointerDown = true), true);
document.addEventListener('pointerup', () => {
  pointerDown = false;
  flushAfterUp();
}, true);
document.addEventListener('dragend', () => {
  pointerDown = false;
  flushAfterUp();
}, true);
function afterPointer(fn) {
  if (pointerDown) afterUp.push(fn);
  else setTimeout(fn, 0);
}

function startJot(t) {
  jot = { uid: t.uid, text: '' };
  render();
  const input = els.list.querySelector('.jot');
  input?.focus();
  input?.scrollIntoView({ block: 'nearest' });
}

function endJot() {
  if (!jot) return;
  jot = null;
  render();
}

/** 记下这一句。rerender=false（失焦时）：先不动列表，等点击结束再去掉输入框、写入笔记 */
function submitJot(rerender = true) {
  const j = jot;
  if (!j) return;
  jot = null;
  const text = j.text.trim();
  const save = () => {
    if (!text) return;
    noteQueue = noteQueue
      .then(async () => {
        const t = state.tasks.find((x) => x.uid === j.uid);
        if (!t) return;
        const key = t.note || (await invoke('note_key', { scope: 'todo', id: t.id, created: t.created, text: t.text }));
        // 与暂停分隔一致：最新的记在最前面；刚好被 agent 改了就重读一次再写
        for (let i = 0; ; i++) {
          const doc = await invoke('read_note', { key });
          const rest = doc.content.trim() ? `\n${doc.content.trimEnd()}` : '';
          try {
            await invoke('write_note', { key, content: `### ⏸ ${NoteEditor.localTs()}\n${text}${rest}`, prune: false, base: doc.version });
            break;
          } catch (e) {
            if (i || !NoteEditor.isConflict(e)) throw e;
          }
        }
        await refresh();
        toast(tr('jotSaved'));
      })
      .catch((e) => toast(tErr(e), true));
  };
  if (rerender) {
    render();
    return save();
  }
  afterPointer(() => {
    if (!jot && dragFrom < 0 && els.list.querySelector('.jot')) render();
    save();
  });
}

// 暂停：任务下方记一句（笔记正打开着就直接在笔记里插分隔）；继续有笔记的任务：打开笔记，接上当时的上下文
async function autoOpenCard(t, from, to) {
  if (!settings.auto_note) return;
  const cur = findTask('todo', t);
  if (!cur || statusOf(cur) !== to) return; // 操作失败
  if (to === 'paused') {
    if (isCardOf('todo', cur)) return void openCard('todo', cur, { stamp: true });
    if (cur.note && (await invoke('focus_note_window', { key: cur.note, stamp: true }).catch(() => false))) return;
    startJot(cur);
  } else if (from === 'paused' && cur.has_note) {
    openCard('todo', cur, { focus: 'none' });
  }
}

// 列表刷新后核对打开着的笔记属于哪个任务（行号可能已变）；找不到、或已不在当前筛选里就关掉
function reconcileCard() {
  if (jot && !state.tasks.some((x) => x.uid === jot.uid)) jot = null;
  if (!card) return;
  const t = findTask(card.scope, card);
  if (!t || (state.filter && !t.projects.includes(state.filter))) {
    const c = card;
    if (c.conflict) mergeOnClose(c);
    else saveNote(c, true);
    card = null;
    return;
  }
  card.id = t.id;
  card.key = card.key || t.note || null;
}

/** 确保有笔记编号（第一次插入图片、文件时申请） */
async function ensureCardKey(c) {
  if (!c.key) {
    await noteQueue;
    c.key = c.key || (await invoke('note_key', { scope: c.scope, id: c.id, created: c.created, text: c.text }));
  }
  return c.key;
}

/* ---------- 笔记栏 ---------- */

function renderPane() {
  if (els.pane.hidden) return;
  const t = card && findTask(card.scope, card);
  els.pane.classList.toggle('empty', !t);
  els.paneEmpty.hidden = !!t;
  if (!t) {
    // 宽窗口、没选任务：提示选一个（正在载入时先空着）
    els.paneEmpty.replaceChildren(...(cardOpening ? [] : [emptyEl('notes', tr('paneEmpty'))]));
    els.paneOutline.hidden = true;
    return;
  }
  if (document.activeElement !== els.paneTitle) els.paneTitle.value = card.titleDraft ?? t.text;
  els.paneTitle.readOnly = card.scope === 'done';
  els.paneTitle.title = card.scope === 'done' ? '' : tr('clickEditTitle');
  els.paneMeta.replaceChildren(card.scope === 'record' ? recordMeta(t) : metaEl(t, card.scope === 'done'));
  syncModeUi();
}

/* 大纲：阅读时列出标题和分隔（点击跳过去）、「只看最新一段」、笔记里的附件 */

const OUTLINE_KEY = 'tinytd.outline';
let outlineOn = localStorage.getItem(OUTLINE_KEY) !== '0';
let latestOnly = false;
const stampTime = (h) => /\d{4}-\d{2}-\d{2} \d{2}:\d{2}/.exec(h.textContent)?.[0] || '';

// 只看最新一段：时间最晚的那个分隔，到下一个分隔为止
function applyLatest() {
  const read = els.noteRead;
  const kids = [...read.children];
  kids.forEach((n) => n.classList.remove('latest'));
  const stamps = kids.filter((n) => n.classList.contains('stamp') && stampTime(n));
  const on = latestOnly && card?.mode === 'read' && stamps.length >= 2;
  read.classList.toggle('only-latest', on);
  if (!on) return;
  const top = stamps.reduce((a, b) => (stampTime(b) > stampTime(a) ? b : a));
  for (let n = top; n && (n === top || !n.classList.contains('stamp')); n = n.nextElementSibling) n.classList.add('latest');
}

function renderOutline() {
  const box = els.paneOutline;
  els.paneOutlineBtn.classList.toggle('on', outlineOn);
  applyLatest();
  const read = els.noteRead;
  const show = wide && !!card && outlineOn && card.mode === 'read';
  const heads = show ? [...read.children].filter((n) => /^H[1-6]$/.test(n.nodeName)) : [];
  const files = show ? [...read.querySelectorAll('.att, img')] : [];
  box.hidden = !heads.length && !files.length;
  if (box.hidden) return void box.replaceChildren();
  const parts = [];
  const cap = (text) => {
    const h = document.createElement('div');
    h.className = 'outline-cap';
    h.textContent = text;
    parts.push(h);
  };
  const item = (cls, text, onClick) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = `outline-item ${cls}`;
    b.textContent = text;
    b.title = text;
    b.addEventListener('click', onClick);
    parts.push(b);
    return b;
  };
  if (heads.length) {
    cap(tr('outline'));
    for (const h of heads) {
      const cls = h.classList.contains('stamp') ? 'stamp' : `lv${h.nodeName[1]}`;
      item(cls, h.textContent.trim() || '…', () => {
        if (latestOnly && !h.classList.contains('latest')) {
          latestOnly = false;
          renderOutline();
        }
        h.scrollIntoView({ block: 'start', behavior: 'smooth' });
      });
    }
    if (read.querySelectorAll(':scope > .stamp').length >= 2) {
      item('toggle', tr(latestOnly ? 'outlineAll' : 'outlineLatest'), () => {
        latestOnly = !latestOnly;
        renderOutline();
        els.paneScroll.scrollTop = 0;
      });
    }
  }
  if (files.length) {
    cap(`${tr('outlineFiles')} · ${files.length}`);
    const imgs = files.filter((n) => n.nodeName === 'IMG');
    for (const f of files) {
      const img = f.nodeName === 'IMG';
      const name = img ? (f.dataset.src || '').split('/').pop() : f.textContent;
      const b = item('file', name, () => (img ? NoteEditor.viewImages(imgs, imgs.indexOf(f)) : NoteEditor.openChip(f, toast)));
      const ext = document.createElement('span');
      ext.className = 'outline-ext';
      ext.textContent = (img ? name.split('.').pop() : f.dataset.ext) || 'file';
      b.prepend(ext);
    }
  }
  box.replaceChildren(...parts);
}

/* ---------- 窄窗口时：悬停笔记标记预览开头 ---------- */

let peekTimer = 0;
const peekEl = document.createElement('div');
peekEl.className = 'note-peek doc-view note-read';
peekEl.hidden = true;
document.body.appendChild(peekEl);

async function showPeek(mark, t) {
  if (!t.note || wide || !mark.isConnected) return;
  let doc;
  try {
    doc = await invoke('read_note', { key: t.note });
  } catch {
    return;
  }
  if (!mark.matches(':hover') || !doc.content.trim()) return;
  peekEl.innerHTML = MD.render(doc.content.split('\n').slice(0, 40).join('\n'), noteSrc);
  peekEl.querySelectorAll('input').forEach((n) => (n.disabled = true));
  const r = (mark.closest('.row') || mark).getBoundingClientRect();
  const w = Math.min(360, innerWidth - 24);
  peekEl.style.width = `${w}px`;
  peekEl.style.left = `${Math.max(12, Math.min(r.right - w, innerWidth - w - 12))}px`;
  peekEl.hidden = false;
  const h = peekEl.offsetHeight;
  const below = r.bottom + 4;
  peekEl.style.top = `${below + h <= innerHeight - 8 ? below : Math.max(8, r.top - 4 - h)}px`;
}

function hidePeek() {
  clearTimeout(peekTimer);
  peekEl.hidden = true;
}
els.list.addEventListener('scroll', hidePeek);

/* ---------- 窗口：宽窄由用户决定（◫ / Ctrl+\ 或直接拖），布局跟着窗口宽度走 ---------- */

// 窄窗口只有列表，点任务后笔记盖住列表（← 回到列表）；宽窗口左边列表、右边笔记。
// 两种宽度各自记住窗口大小；没记过时用默认值。点任务永远不改窗口大小
const WIDE_MIN = 700;
const MIN_W = 360; // 默认字号下英文顶栏（页签 + 按钮）不被挤压的最小宽度
const SIDE_MIN = 360;
const LAYOUTS = {
  simple: { w: 380, minH: 520 },
  split: { w: 1080, minH: 480 },
};
const SIZE_KEY = 'tinytd.size.';
const SIDE_KEY = 'tinytd.sideW';
const modeOfWidth = () => (innerWidth >= WIDE_MIN ? 'split' : 'simple');

function applyLayout() {
  const w = modeOfWidth() === 'split';
  const changed = w !== wide;
  if (changed) {
    wide = w;
    hidePeek();
  }
  const reading = !!card || cardOpening;
  document.documentElement.classList.toggle('split', wide);
  els.pane.hidden = !wide && !reading;
  els.splitHandle.hidden = !wide;
  els.layoutBtn.classList.toggle('on', wide);
  els.layoutBtn.title = tr(wide ? 'layoutNarrow' : 'layoutWide');
  if (!wide) els.paneOutline.hidden = true;
  // 宽窄变了：键盘焦点跟到看得见的那一边（列表 / 盖住列表的笔记）
  if (changed && (document.activeElement === els.list || document.activeElement === els.paneScroll)) focusBase();
}

// 最大化时不记、不动窗口大小（问窗口本身；浏览器里调试时按宽度估计）
const appWin = window.__TAURI__?.window?.getCurrentWindow?.();
const maximized = async () => (appWin ? appWin.isMaximized().catch(() => false) : innerWidth >= screen.availWidth - 16);

// 程序调整窗口期间不记大小：那时读到的还是上一个状态的宽度
let resizing = 0;

async function rememberSize() {
  if (resizing) return;
  const key = SIZE_KEY + modeOfWidth();
  const size = { w: innerWidth, h: innerHeight };
  if (await maximized()) return;
  try {
    localStorage.setItem(key, JSON.stringify(size));
  } catch {}
}

async function resizeFor(mode) {
  resizing++;
  try {
    const L = LAYOUTS[mode];
    let size = null;
    try {
      size = JSON.parse(localStorage.getItem(SIZE_KEY + mode));
    } catch {}
    const args = { width: size?.w || L.w, height: size?.h || Math.max(innerHeight, L.minH), minWidth: MIN_W, minHeight: L.minH };
    await invoke('resize_main', args).catch((e) => toast(tErr(e), true));
    await new Promise((r) => setTimeout(r, 150)); // 等窗口尺寸真正生效
  } finally {
    resizing--;
  }
}

/** ◫ 在窄、宽两种窗口大小之间切换（最大化时也会先还原）；打开着的笔记跟着过去 */
async function toggleWide() {
  if (resizing) return;
  const to = wide ? 'simple' : 'split';
  hidePeek();
  if (card && card.dirty) saveNote(card, false);
  await rememberSize();
  saveSettings({ layout: to });
  await resizeFor(to);
  render();
  els.list.querySelector('.row.selected')?.scrollIntoView({ block: 'nearest' });
}

// 用户自己拖动窗口：记下大小；越过宽窄分界时记住新的宽窄（下次启动按它恢复）
async function onUserResize() {
  if (resizing || (await maximized())) return;
  rememberSize();
  const mode = modeOfWidth();
  if (settings.layout !== mode) saveSettings({ layout: mode });
}

let sizeTimer = 0;
window.addEventListener('resize', () => {
  hidePeek();
  if ((modeOfWidth() === 'split') !== wide) render();
  clearTimeout(sizeTimer);
  sizeTimer = setTimeout(onUserResize, 400);
  if (wide) setSideW(sideW);
});

// 中间的分隔条：拖动调整列表宽度，双击恢复默认
let sideW = Number(localStorage.getItem(SIDE_KEY)) || 380;
function setSideW(px) {
  const w = Math.round(Math.min(Math.max(px, SIDE_MIN), Math.max(SIDE_MIN, innerWidth - 400)));
  document.documentElement.style.setProperty('--side-w', `${w}px`);
  return w;
}
setSideW(sideW);
els.splitHandle.addEventListener('pointerdown', (e) => {
  if (e.button !== 0) return;
  e.preventDefault();
  els.splitHandle.setPointerCapture(e.pointerId);
  els.splitHandle.classList.add('dragging');
  const move = (ev) => (sideW = setSideW(ev.clientX));
  const up = () => {
    els.splitHandle.classList.remove('dragging');
    els.splitHandle.removeEventListener('pointermove', move);
    els.splitHandle.removeEventListener('pointerup', up);
    try {
      localStorage.setItem(SIDE_KEY, sideW);
    } catch {}
  };
  els.splitHandle.addEventListener('pointermove', move);
  els.splitHandle.addEventListener('pointerup', up);
});
els.splitHandle.addEventListener('dblclick', () => {
  sideW = setSideW(380);
  localStorage.removeItem(SIDE_KEY);
});

/* 键盘：宽窗口时 ↑/↓ 换任务；Enter / E 编辑；Esc 从编辑回到阅读，再按关掉笔记；Ctrl+\ 切换窗口宽窄 */
function moveSelection(delta) {
  if (cardOpening) return;
  const rows = [...els.list.querySelectorAll('.row')];
  if (!rows.length) return;
  const cur = rows.findIndex((r) => r.classList.contains('selected'));
  const next = rows[cur < 0 ? (delta > 0 ? 0 : rows.length - 1) : Math.min(rows.length - 1, Math.max(0, cur + delta))];
  if (!next || next.classList.contains('selected')) return;
  const t = listOf(state.tab)[+next.dataset.id];
  if (t) openCard(state.tab, t, { focus: 'none' });
}

window.addEventListener('keydown', (e) => {
  if (recording || !els.settings.hidden) return;
  if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.code === 'Backslash') {
    e.preventDefault();
    return void toggleWide();
  }
  if (e.ctrlKey || e.altKey || e.metaKey || e.isComposing) return;
  if (e.target.closest?.('input, textarea, select, [contenteditable="true"]')) return;
  if (wide && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
    e.preventDefault();
    moveSelection(e.key === 'ArrowDown' ? 1 : -1);
  } else if (card?.mode === 'read' && (e.key === 'e' || e.key === 'E' || e.key === 'Enter')) {
    e.preventDefault();
    setNoteMode('edit');
  }
});

els.paneTitle.addEventListener('input', () => card && (card.titleDraft = els.paneTitle.value));
els.paneTitle.addEventListener('keydown', (e) => {
  e.stopPropagation();
  if (e.key === 'Enter') {
    e.preventDefault();
    commitTitle();
    noteFromTitle();
  } else if (e.key === 'Escape') {
    e.preventDefault();
    if (card) {
      card.titleDraft = null;
      els.paneTitle.value = card.text;
    }
    focusBase();
  }
});
els.paneTitle.addEventListener('blur', () => commitTitle());

/* ---------- tinytd://task/<id>、tinytd://record/<id> 链接：定位到任务 / 归档并打开它的笔记 ---------- */

async function openTaskByUid(uid) {
  const find = () => {
    for (const scope of ['todo', 'done', 'record']) {
      const t = listOf(scope).find((x) => x.uid === uid);
      if (t) return [scope, t];
    }
    return null;
  };
  await noteQueue;
  await refresh().catch(() => {});
  const hit = find();
  if (!hit) return void toast(tr('taskNotFound', uid), true);
  const [scope, t] = hit;
  if (state.filter && !t.projects.includes(state.filter)) setFilter('');
  if (state.tab !== scope) setTab(scope);
  await openCard(scope, t, { focus: 'none' });
  els.list.querySelector('.row.selected')?.scrollIntoView({ block: 'nearest' });
}

/* ---------- agent 通过 MCP 改了数据：刷新列表，重新载入打开着的笔记 ---------- */

let extPending = null; // { notes, deleted }：攒着还没刷新的改动
let extTimer = 0;

// 正在拖动、确认删除、打开笔记、记一句时先不刷新，免得打断操作
const extBusy = () =>
  dragFrom >= 0 || !!state.confirmKey || cardOpening || !!jot || !!els.list.querySelector('.row.completing');

function onExternalChange(fx) {
  const p = (extPending ||= { notes: new Set(), deleted: new Set() });
  fx.notes.forEach((k) => {
    p.notes.add(k);
    if (card?.key !== k) fresh.add(k); // 正在看的这篇会直接重新载入，不算没看过
  });
  fx.deleted.forEach((k) => p.deleted.add(k));
  // 任务连同笔记被删了：右栏里的笔记不再保存
  if (card?.key && p.deleted.has(card.key)) {
    clearTimeout(card.timer);
    card.dirty = card.touched = card.conflict = false;
  }
  flushExternal();
}

function flushExternal() {
  clearTimeout(extTimer);
  if (!extPending) return;
  if (extBusy()) {
    extTimer = setTimeout(flushExternal, 400);
    return;
  }
  const p = extPending;
  extPending = null;
  noteQueue = noteQueue
    .then(refresh)
    .then(() => card?.key && p.notes.has(card.key) && reloadCardNote(card))
    .catch(() => {});
}

/** 打开着的笔记被别处改写：没有未保存的编辑就载入新内容；有的话立即保存，对不上会提示冲突。
 *  quiet：不提示（独立窗口里保存的） */
async function reloadCardNote(c, quiet = false) {
  if (c.conflict) return;
  if (c.dirty) return void saveNote(c, false); // 不等它：可能正在 noteQueue 里执行
  const doc = await invoke('read_note', { key: c.key });
  if (card !== c || c.dirty || c.conflict) return;
  fresh.delete(c.key);
  if (doc.version === c.version) return;
  const focused = els.noteEditor.contains(document.activeElement);
  c.md = doc.content;
  c.version = doc.version;
  c.stamp = c.orig = null;
  fillEditor(c);
  paintRead(c);
  if (focused) placeCaret(els.noteEditor, true);
  if (!quiet) toast(tr('noteUpdated'));
}

(() => {
  const noteEd = NoteEditor.attach(els.noteEditor, {
    session: () => card,
    ensureKey: ensureCardKey,
    changed: () => {
      if (!card) return;
      card.dirty = card.touched = true;
      scheduleNoteSave(card);
    },
    toast,
  });
  // 阅读时点「添加文件」：先进入编辑，文件插在末尾
  pickNoteFiles = () => {
    if (!card || card.locked) return;
    if (card.mode !== 'edit') {
      setNoteMode('edit');
      placeCaret(els.noteEditor, true);
    }
    noteEd.pickFiles();
  };
  NoteEditor.reader(els.noteRead, {
    toast,
    toggle: toggleTaskBox,
    edit: (line) => setNoteMode('edit', { line }),
  });
  for (const b of [els.paneAttach, els.paneEdit]) {
    b.addEventListener('mousedown', (e) => e.preventDefault()); // 不抢走笔记里的光标
  }
  els.paneAttach.addEventListener('click', () => pickNoteFiles());
  els.paneEdit.addEventListener('click', () => card && setNoteMode(card.mode === 'read' ? 'edit' : 'read'));
  els.panePop.addEventListener('click', popOutCard);
  els.paneBack.addEventListener('click', () => closeCard());
  els.paneClose.addEventListener('click', () => closeCard());
  els.layoutBtn.addEventListener('click', toggleWide);
  els.layoutBtn.replaceChildren(icon('split'));
  els.paneOutlineBtn.replaceChildren(icon('outline'));
  els.paneAttach.replaceChildren(icon('clip'));
  els.panePop.replaceChildren(icon('popout'));
  els.paneClose.replaceChildren(icon('x'));
  els.paneOutlineBtn.addEventListener('click', () => {
    outlineOn = !outlineOn;
    try {
      localStorage.setItem(OUTLINE_KEY, outlineOn ? '1' : '0');
    } catch {}
    renderOutline();
  });
  // 编辑时点正文下方空白处：光标放到末尾
  els.paneScroll.addEventListener('mousedown', (e) => {
    if (card?.mode !== 'edit' || e.target.closest('#note-box, .pane-head')) return;
    e.preventDefault();
    els.noteEditor.focus();
    placeCaret(els.noteEditor, true);
  });
  // Esc：编辑时回到阅读；阅读时关掉笔记（窄窗口时回到列表）
  window.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || !card || recording || !els.settings.hidden) return;
    e.preventDefault();
    if (card.mode === 'edit') setNoteMode('read');
    else closeCard();
  });
  // 窗口被收起 / 切走时立即保存
  window.addEventListener('blur', () => card && saveNote(card, false));
  // 拖进窗口的文件不处理时，阻止 WebView 直接打开它而离开应用
  window.addEventListener('dragover', (e) => e.dataTransfer.types.includes('Files') && e.preventDefault());
  window.addEventListener('drop', (e) => e.dataTransfer.types.includes('Files') && e.preventDefault());
})();

/* ---------- 设置 ---------- */

const DEFAULT_SETTINGS = { close_action: 'minimize', theme: 'auto', lang: 'zh', font: '', font_size: 13, hotkey: 'Ctrl+K', auto_note: true, layout: 'simple' };
const FONT_PRESETS = [
  ['微软雅黑', '"Microsoft YaHei UI", "Microsoft YaHei"'],
  ['Segoe UI', '"Segoe UI"'],
  ['宋体 / SimSun', '"SimSun", "宋体"'],
  ['楷体 / KaiTi', '"KaiTi", "楷体"'],
  ['Consolas', 'Consolas, "Cascadia Mono", monospace'],
  ['Georgia', 'Georgia, serif'],
];
const CUSTOM = '__custom__';

let settings = { ...DEFAULT_SETTINGS };
const darkQuery = window.matchMedia('(prefers-color-scheme: dark)');

function applyTheme() {
  const dark = settings.theme === 'dark' || (settings.theme === 'auto' && darkQuery.matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
}
darkQuery.addEventListener('change', applyTheme);

function applyFont() {
  const root = document.documentElement.style;
  if (settings.font) root.setProperty('--font-user', `${settings.font}, `);
  else root.removeProperty('--font-user');
  root.setProperty('--fs', `${settings.font_size}px`);
}

function rebuildFontOptions() {
  els.setFont.replaceChildren();
  const add = (value, label) => {
    const o = document.createElement('option');
    o.value = value;
    o.textContent = label;
    els.setFont.appendChild(o);
  };
  add('', tr('fontDefault'));
  for (const [label, value] of FONT_PRESETS) add(value, label);
  add(CUSTOM, tr('fontCustom'));
}

function radioValue(group) {
  return group.querySelector('input:checked')?.value;
}
function setRadio(group, value) {
  for (const r of group.querySelectorAll('input[type="radio"]')) r.checked = r.value === value;
}

function syncFontSize(size) {
  const min = Number(els.setFontSize.min);
  const max = Number(els.setFontSize.max);
  els.setFontSize.value = size;
  els.setFontSize.style.setProperty('--p', `${((size - min) / (max - min)) * 100}%`);
  els.fontSizeVal.textContent = `${size}px`;
}

function syncSettingsForm() {
  setRadio(els.setClose, settings.close_action);
  setRadio(els.setTheme, settings.theme);
  setRadio(els.setLang, settings.lang);
  setRadio(els.setAutoNote, settings.auto_note ? 'on' : 'off');
  const isPreset = settings.font === '' || FONT_PRESETS.some(([, v]) => v === settings.font);
  els.setFont.value = isPreset ? settings.font : CUSTOM;
  els.fieldFontCustom.hidden = isPreset;
  els.setFontCustom.value = isPreset ? '' : settings.font.replace(/^"(.*)"$/, '$1');
  syncFontSize(settings.font_size);
  stopRecording();
  els.setHotkey.textContent = settings.hotkey;
  els.hotkeyReset.hidden = settings.hotkey === DEFAULT_SETTINGS.hotkey;
  syncMcpForm();
}

function applySettings() {
  setLang(settings.lang);
  rebuildFontOptions();
  applyTheme();
  applyFont();
  applyLayout();
  syncSettingsForm();
  resetClear();
  render();
}

async function saveSettings(patch) {
  const prev = settings;
  settings = { ...settings, ...patch };
  applyTheme();
  applyFont();
  if (patch.lang !== undefined) applySettings();
  try {
    settings = await invoke('set_settings', { settings });
  } catch (e) {
    settings = prev;
    applySettings();
    toast(tErr(e), true);
  }
  syncSettingsForm();
}

// 自定义字体名：单个名字自动加引号；含逗号/引号则视为完整 font-family 原样使用
function customFontValue() {
  const v = els.setFontCustom.value.trim();
  return /[",]/.test(v) || v === '' ? v : `"${v}"`;
}

els.setClose.addEventListener('change', () => saveSettings({ close_action: radioValue(els.setClose) }));
els.setTheme.addEventListener('change', () => saveSettings({ theme: radioValue(els.setTheme) }));
els.setLang.addEventListener('change', () => saveSettings({ lang: radioValue(els.setLang) }));
els.setAutoNote.addEventListener('change', () => saveSettings({ auto_note: radioValue(els.setAutoNote) === 'on' }));
els.setFont.addEventListener('change', () => {
  if (els.setFont.value === CUSTOM) {
    els.fieldFontCustom.hidden = false;
    els.setFontCustom.focus();
    if (els.setFontCustom.value.trim()) saveSettings({ font: customFontValue() });
  } else {
    saveSettings({ font: els.setFont.value });
  }
});
els.setFontCustom.addEventListener('change', () => saveSettings({ font: customFontValue() }));
els.setFontCustom.addEventListener('keydown', (e) => e.stopPropagation());
els.setFontSize.addEventListener('input', () => {
  settings.font_size = Number(els.setFontSize.value);
  syncFontSize(settings.font_size);
  applyFont();
});
els.setFontSize.addEventListener('change', () => saveSettings({ font_size: Number(els.setFontSize.value) }));

/* 热键录制：点按钮后按下组合键即保存，Esc 或失焦取消 */
const HOTKEY_CODE = /^(Key[A-Z]|Digit\d|F\d{1,2}|Space|Enter|Tab|Arrow(Up|Down|Left|Right)|Backspace|Delete|Insert|Home|End|PageUp|PageDown|Backquote|Minus|Equal|Bracket(Left|Right)|Backslash|Semicolon|Quote|Comma|Period|Slash)$/;
let recording = false;

function stopRecording() {
  recording = false;
  els.setHotkey.classList.remove('recording');
  els.setHotkey.textContent = settings.hotkey;
}

function startRecording() {
  recording = true;
  els.setHotkey.classList.add('recording');
  els.setHotkey.textContent = tr('hotkeyPress');
}

function comboFromEvent(e) {
  const mods = [];
  if (e.ctrlKey) mods.push('Ctrl');
  if (e.altKey) mods.push('Alt');
  if (e.shiftKey) mods.push('Shift');
  if (e.metaKey) mods.push(/Mac/i.test(navigator.platform) ? 'Cmd' : 'Super');
  const key = e.code.replace(/^Key|^Digit/, '');
  return { mods, key };
}

els.setHotkey.addEventListener('click', () => (recording ? stopRecording() : startRecording()));
els.setHotkey.addEventListener('blur', () => recording && stopRecording());
els.hotkeyReset.addEventListener('click', () => saveSettings({ hotkey: DEFAULT_SETTINGS.hotkey }));
window.addEventListener(
  'keydown',
  (e) => {
    if (!recording) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.key === 'Escape' && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) return stopRecording();
    if (!HOTKEY_CODE.test(e.code)) return; // 仅按下修饰键时继续等待
    const { mods, key } = comboFromEvent(e);
    if (mods.length === 0) return toast(tr('hotkeyNeedMod'), true);
    stopRecording();
    saveSettings({ hotkey: [...mods, key].join('+') });
  },
  true,
);

/* MCP 服务：默认关闭；地址、端口、白名单改完（失焦）即保存并重启服务 */
let mcp = null; // { config, status }
let keyResetArmed = false;
let keyResetTimer = 0;

function setIconBtn(btn, name) {
  btn.replaceChildren(icon(name));
}

function syncMcpForm() {
  if (!mcp) return;
  const { config: c, status: s } = mcp;
  setRadio(els.setMcp, c.enabled ? 'on' : 'off');
  const idle = (el) => document.activeElement !== el;
  if (idle(els.mcpHost)) els.mcpHost.value = c.host;
  if (idle(els.mcpPort)) els.mcpPort.value = c.port;
  if (idle(els.mcpAllow)) els.mcpAllow.value = c.allowlist.join('\n');
  els.mcpKey.value = c.key;
  els.mcpKeyShow.title = tr(els.mcpKey.type === 'password' ? 'mcpKeyShow' : 'mcpKeyHide');
  els.mcpKeyShow.hidden = els.mcpKeyCopy.hidden = !c.key;
  els.mcpKeyReset.hidden = !c.key;
  const running = s.running && s.url;
  const warn = running && c.allowlist.length === 0;
  els.mcpDot.className = s.error || warn ? 'dot err' : running ? 'dot on' : 'dot';
  els.mcpStatus.className = s.error || warn ? 'status-text err' : 'status-text';
  els.mcpStatus.textContent = s.error ? tErr(s.error) : warn ? tr('mcpAllowEmpty') : running ? tr('mcpRunning', s.url) : tr('mcpOff');
  els.mcpUrlCopy.hidden = els.mcpConfigCopy.hidden = !running;
}

function showMcpKey(on) {
  els.mcpKey.type = on ? 'text' : 'password';
  setIconBtn(els.mcpKeyShow, on ? 'eyeOff' : 'eye');
  els.mcpKeyShow.title = tr(on ? 'mcpKeyHide' : 'mcpKeyShow');
}

function resetKeyArm() {
  keyResetArmed = false;
  clearTimeout(keyResetTimer);
  els.mcpKeyReset.classList.remove('confirm');
  setIconBtn(els.mcpKeyReset, 'refresh');
}

async function loadMcp() {
  try {
    mcp = await invoke('get_mcp');
  } catch (e) {
    toast(tErr(e), true);
  }
  syncMcpForm();
}

async function saveMcp(patch) {
  if (!mcp) return;
  const c = { ...mcp.config, ...patch };
  if (!(Number.isInteger(c.port) && c.port >= 1 && c.port <= 65535)) {
    toast(tErr('端口无效'), true);
    return syncMcpForm();
  }
  try {
    mcp = await invoke('set_mcp', { enabled: c.enabled, host: c.host, port: c.port, allowlist: c.allowlist });
  } catch (e) {
    toast(tErr(e), true);
  }
  syncMcpForm();
}

const copyAndToast = (text, msg) => NoteEditor.copyText(text).then(() => toast(msg));

els.setMcp.addEventListener('change', () => saveMcp({ enabled: radioValue(els.setMcp) === 'on' }));
els.mcpHost.addEventListener('change', () => saveMcp({ host: els.mcpHost.value.trim() }));
els.mcpPort.addEventListener('change', () => saveMcp({ port: Number(els.mcpPort.value.trim()) }));
els.mcpAllow.addEventListener('change', () => saveMcp({ allowlist: els.mcpAllow.value.split(/[\s,]+/).filter(Boolean) }));
for (const el of [els.mcpHost, els.mcpPort]) {
  el.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'Enter') el.blur();
  });
}
els.mcpAllow.addEventListener('keydown', (e) => e.stopPropagation());
els.mcpKeyShow.addEventListener('click', () => showMcpKey(els.mcpKey.type === 'password'));
els.mcpKeyCopy.addEventListener('click', () => copyAndToast(els.mcpKey.value, tr('copied')));
els.mcpKeyReset.addEventListener('click', async () => {
  if (!keyResetArmed) {
    keyResetArmed = true;
    els.mcpKeyReset.textContent = tr('confirm');
    els.mcpKeyReset.classList.add('confirm');
    keyResetTimer = setTimeout(resetKeyArm, 2200);
    return;
  }
  resetKeyArm();
  try {
    mcp = await invoke('reset_mcp_key');
    toast(tr('mcpKeyResetDone'));
  } catch (e) {
    toast(tErr(e), true);
  }
  syncMcpForm();
});
els.mcpUrlCopy.addEventListener('click', () => mcp?.status.url && copyAndToast(mcp.status.url, tr('copied')));
els.mcpConfigCopy.addEventListener('click', () => {
  if (!mcp?.status.url) return;
  const conf = {
    mcpServers: {
      tinytd: { type: 'http', url: mcp.status.url, headers: { Authorization: `Bearer ${mcp.config.key}` } },
    },
  };
  copyAndToast(JSON.stringify(conf, null, 2), tr('mcpConfigCopied'));
});

let closeTimer = 0;
function openSettings() {
  clearTimeout(closeTimer);
  syncSettingsForm();
  showMcpKey(false);
  resetKeyArm();
  loadMcp();
  els.settings.classList.remove('closing');
  els.settings.hidden = false;
}
function closeSettings() {
  if (els.settings.hidden || els.settings.classList.contains('closing')) return;
  els.settings.classList.add('closing');
  closeTimer = setTimeout(() => {
    els.settings.hidden = true;
    els.settings.classList.remove('closing');
    els.add.focus();
  }, 160);
}
els.settingsBtn.addEventListener('click', openSettings);
els.settingsClose.addEventListener('click', closeSettings);
window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && !els.settings.hidden) closeSettings();
});

/* ---------- 启动 ---------- */

applySettings();
if (!invoke) {
  els.list.replaceChildren(emptyEl('inbox', tr('openInApp')));
} else {
  invoke('get_settings')
    .then((s) => {
      settings = { ...DEFAULT_SETTINGS, ...s };
      applySettings();
      // 上次用的是宽窗口：恢复过去（窗口总以窄的尺寸创建）
      if (settings.layout === 'split' && modeOfWidth() !== 'split') resizeFor('split').then(render);
    })
    .catch(() => {});
  invoke('data_dir')
    .then((d) => (els.dir.title = d))
    .catch(() => {});
  const getVersion = window.__TAURI__?.app?.getVersion;
  if (getVersion) {
    getVersion()
      .then((v) => ($('about').textContent = `tinyTD v${v}`))
      .catch(() => {});
  }
  refresh()
    .then(() => invoke('take_open_task'))
    .then((uid) => uid && openTaskByUid(uid))
    .catch((e) => toast(tErr(e), true));
  const listen = window.__TAURI__?.event?.listen;
  // 独立笔记窗口保存后：刷新列表里的「有笔记」标记；右栏正在只读显示这篇时跟着更新
  listen('note-saved', (e) => {
    const { key, changed } = e.payload || {};
    if (changed) noteQueue = noteQueue.then(refresh).catch(() => {});
    if (card?.locked && card.key === key) noteQueue = noteQueue.then(() => reloadCardNote(card, true)).catch(() => {});
  });
  // 独立笔记窗口看过 agent 的修改
  listen('note-seen', (e) => fresh.delete(e.payload) && render());
  // 独立笔记窗口关了：右栏里这篇笔记恢复可编辑
  listen('note-window-closed', (e) => {
    const c = card;
    if (!c || c.key !== e.payload || !c.locked) return;
    c.locked = false;
    syncModeUi();
    noteQueue = noteQueue.then(() => reloadCardNote(c, true)).catch(() => {});
  });
  // agent 通过 MCP 改了任务 / 笔记
  listen('data-changed', (e) => onExternalChange(e.payload));
  // 点了 tinytd://task/<id> 链接
  listen('open-task', (e) => openTaskByUid(e.payload));
  // 进行中时长每 30 秒刷新一次，只改文字，不打断编辑/拖拽
  setInterval(() => {
    for (const tag of document.querySelectorAll('.doing-tag')) {
      tag.textContent = doingLabel(tag.dataset.started, Number(tag.dataset.spent));
    }
  }, 30000);
  els.add.focus();
  // 通过托盘/热键唤起窗口时：在写笔记就回到笔记，打开着笔记就回到列表，否则聚焦输入框
  window.addEventListener('focus', () => {
    if (document.activeElement !== document.body) return;
    if (card?.mode === 'edit') els.noteEditor.focus();
    else if (card) focusBase();
    else els.add.focus();
  });
}

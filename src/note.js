// tinyTD 独立笔记窗口：一个任务的笔记，可自由调整大小，适合看长代码、截图。
// 有内容时先显示阅读视图，双击 / E / ✎ 进入编辑，Esc 回到阅读
const invoke = window.__TAURI__?.core?.invoke;
const NOTE = window.__TINYTD_NOTE__ || {}; // 由后端在创建窗口时注入：{ key, title }
const NOTE_WIN_KEY = 'tinytd.noteWin'; // 与主窗口共用：下次打开沿用这个尺寸
const $ = (id) => document.getElementById(id);
const ed = $('note-editor');
const read = $('note-read');
const box = $('note-box');
const win = window.__TAURI__?.window?.getCurrentWindow?.();
const darkQuery = window.matchMedia('(prefers-color-scheme: dark)');
const { placeCaret, placeholderLine, noteSrc } = NoteEditor;

// md / version：最近一次载入或保存的正文与版本；mode：'read' | 'edit'；conflict：保存时发现笔记被别处改过
const sess = { key: NOTE.key, dirty: false, touched: false, stamp: null, orig: null, md: '', version: '', mode: 'read', conflict: false };
let saveTimer = 0;
let queue = Promise.resolve();
let failed = false;
let gone = false; // 任务已被删除：不再保存
let look = null;

let toastTimer = 0;
function toast(msg, isErr = false) {
  const el = $('toast');
  el.textContent = msg;
  el.classList.toggle('err', isErr);
  el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (el.hidden = true), 2400);
}

function applyLook(s) {
  look = s;
  setLang(s.lang);
  const dark = s.theme === 'dark' || (s.theme === 'auto' && darkQuery.matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  const root = document.documentElement.style;
  if (s.font) root.setProperty('--font-user', `${s.font}, `);
  else root.removeProperty('--font-user');
  root.setProperty('--fs', `${s.font_size}px`);
  syncUi();
}
darkQuery.addEventListener('change', () => look && applyLook(look));

// 看过这篇笔记（包括 agent 的修改）：主窗口去掉列表上的「已更新」标记
const seen = () => Promise.resolve(window.__TAURI__?.event?.emitTo?.('main', 'note-seen', sess.key)).catch(() => {});

/* ---------- 阅读 / 编辑 ---------- */

const PENCIL = NoteEditor.PENCIL;
const EYE = '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="2.8"/>';
const svg = (d) =>
  `<svg class="i" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;

function syncUi() {
  const reading = sess.mode === 'read';
  const btn = $('btn-edit');
  btn.innerHTML = svg(reading ? PENCIL : EYE);
  btn.title = tr(reading ? 'editNote' : 'doneEdit');
  $('note-hint').textContent = tr(reading ? 'readHint' : 'noteHint');
  NoteEditor.bar($('note-bar'), sess.conflict ? 'conflict' : null, onBarAct);
}

function fillEditor() {
  if (sess.md.trim()) ed.innerHTML = MD.toHtml(sess.md, noteSrc);
  else ed.replaceChildren(placeholderLine());
}

function paint() {
  NoteEditor.renderRead(read, sess.md, false);
  NoteEditor.setMode(box, sess.mode);
  syncUi();
}

function setMode(mode, line = null) {
  if (gone || sess.mode === mode) {
    if (mode === 'edit') ed.focus();
    return;
  }
  if (mode === 'read' && sess.conflict) return void toast(tr('conflictFirst'), true);
  sess.mode = mode;
  if (mode === 'edit') {
    if (!sess.dirty) fillEditor();
    NoteEditor.setMode(box, 'edit');
    ed.focus();
    NoteEditor.caretToLine(ed, line);
    return syncUi();
  }
  NoteEditor.dropEmptyStamp(sess);
  if (sess.dirty) save(false);
  if (ed.contains(document.activeElement)) document.activeElement.blur();
  paint();
}

/* ---------- 保存 ---------- */

/** 保存笔记；prune：顺带清理正文不再引用的图片和文件（关窗时）。
 *  带着上次的版本：笔记在此之后被 agent 改过就不写入，提示冲突 */
function save(prune) {
  clearTimeout(saveTimer);
  if (gone || sess.conflict || (!sess.dirty && !(prune && sess.touched))) return queue;
  const content = sess.dirty ? MD.fromHtml(ed) : sess.md;
  sess.dirty = false;
  sess.md = content;
  queue = queue.then(async () => {
    try {
      sess.version = await invoke('write_note', { key: sess.key, content, prune, base: sess.version });
      failed = false;
    } catch (e) {
      sess.dirty = true;
      if (NoteEditor.isConflict(e)) {
        sess.conflict = true;
        if (sess.mode !== 'edit') {
          sess.mode = 'edit';
          NoteEditor.setMode(box, 'edit');
        }
        return syncUi();
      }
      failed = true;
      toast(`${tr('noteSaveFailed')}：${tErr(e)}`, true);
    }
  });
  return queue;
}

/** 冲突处理：diff 查看差异 / theirs 用对方的 / mine 用我的 / both 都保留（我的接在对方后面） */
function resolve(act) {
  if (!sess.conflict) return queue;
  const mine = MD.fromHtml(ed);
  queue = queue.then(async () => {
    try {
      const theirs = await invoke('read_note', { key: sess.key });
      if (act === 'diff') return NoteEditor.showDiff(theirs.content, mine);
      const content = act === 'theirs' ? theirs.content : act === 'mine' ? mine : NoteEditor.mergeBoth(theirs.content, mine);
      sess.version = act === 'theirs' ? theirs.version : await invoke('write_note', { key: sess.key, content, prune: false, base: theirs.version });
      sess.conflict = sess.dirty = false;
      sess.md = content;
      sess.stamp = sess.orig = null;
      if (act !== 'mine') {
        fillEditor();
        ed.focus();
        placeCaret(ed, act === 'both');
      }
      syncUi();
      toast(tr('conflictResolved'));
    } catch (e) {
      toast(NoteEditor.isConflict(e) ? tr('conflictAgain') : tErr(e), true);
    }
  });
  return queue;
}
const onBarAct = (act) => resolve(act);

/** 阅读视图里勾选任务框：改写原文那一行并保存 */
function toggleTask(line, on, input) {
  const md = !sess.conflict ? MD.toggleTask(sess.md, line, on) : null;
  if (md == null) return void (input.checked = !on);
  input.closest('li')?.classList.toggle('checked', on);
  queue = queue.then(async () => {
    try {
      sess.version = await invoke('write_note', { key: sess.key, content: md, prune: false, base: sess.version });
      sess.md = md;
      sess.touched = true;
      if (!sess.dirty) fillEditor();
    } catch (e) {
      input.checked = !on;
      input.closest('li')?.classList.toggle('checked', !on);
      if (!NoteEditor.isConflict(e)) return void toast(tErr(e), true);
      await reload(true);
      toast(tr('conflictReloaded'));
    }
  });
}

/** 重新载入（agent 改写了这篇笔记）：有未保存的编辑就立即保存，对不上会提示冲突 */
async function reload(quiet) {
  if (sess.conflict) return;
  if (sess.dirty) return void save(false);
  let doc;
  try {
    doc = await invoke('read_note', { key: sess.key });
  } catch (err) {
    return toast(tErr(err), true);
  }
  if (sess.dirty || sess.conflict || doc.version === sess.version) return;
  const focused = ed.contains(document.activeElement);
  sess.md = doc.content;
  sess.version = doc.version;
  sess.stamp = sess.orig = null;
  fillEditor();
  paint();
  if (focused) placeCaret(ed, true);
  seen();
  if (!quiet) toast(tr('noteUpdated'));
}

/* ---------- 交互 ---------- */

const noteEd = NoteEditor.attach(ed, {
  session: () => (gone ? null : sess),
  ensureKey: async () => sess.key,
  changed: () => {
    sess.dirty = sess.touched = true;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => save(false), 800);
  },
  toast,
});
NoteEditor.reader(read, { toast, toggle: toggleTask, edit: (line) => setMode('edit', line) });

for (const id of ['btn-attach', 'btn-edit']) $(id).addEventListener('mousedown', (e) => e.preventDefault()); // 不抢走笔记里的光标
$('btn-attach').addEventListener('click', () => {
  if (sess.mode !== 'edit') {
    setMode('edit');
    placeCaret(ed, true);
  }
  noteEd.pickFiles();
});
$('btn-edit').addEventListener('click', () => setMode(sess.mode === 'read' ? 'edit' : 'read'));

// 编辑时点正文下方空白处：光标放到末尾
$('note-scroll').addEventListener('mousedown', (e) => {
  if (sess.mode !== 'edit' || e.target.closest('#note-box, .note-doc-title')) return;
  e.preventDefault();
  ed.focus();
  placeCaret(ed, true);
});

// E / Enter：编辑；Esc：回到阅读（看图、文件预览打开时由它们先处理 Esc）
window.addEventListener('keydown', (e) => {
  if (e.ctrlKey || e.altKey || e.metaKey || e.isComposing) return;
  if (e.key === 'Escape' && sess.mode === 'edit' && !sess.conflict) {
    e.preventDefault();
    return setMode('read');
  }
  if (sess.mode !== 'read' || e.target.closest?.('input, textarea, [contenteditable="true"]')) return;
  if (e.key === 'e' || e.key === 'E' || e.key === 'Enter') {
    e.preventDefault();
    setMode('edit');
  }
});

// 关窗前先保存（冲突没处理就两个版本都保留）；保存失败时留住窗口一次，再关就不拦了
let closeBlocked = false;
win?.onCloseRequested(async (e) => {
  NoteEditor.dropEmptyStamp(sess);
  if (sess.conflict) await resolve('both');
  await save(true);
  if (sess.conflict) await resolve('both'); // 关窗时的这次保存才发现冲突：同样两个版本都保留
  if ((failed || sess.conflict) && !gone && !closeBlocked) {
    closeBlocked = true;
    e.preventDefault();
  }
});
window.addEventListener('blur', () => save(false));

let sizeTimer = 0;
window.addEventListener('resize', () => {
  clearTimeout(sizeTimer);
  sizeTimer = setTimeout(() => {
    if (innerWidth >= screen.availWidth - 16) return; // 最大化时不记
    try {
      localStorage.setItem(NOTE_WIN_KEY, JSON.stringify({ w: innerWidth, h: innerHeight }));
    } catch {}
  }, 400);
});

// 拖进窗口的文件不处理时，阻止 WebView 直接打开它
window.addEventListener('dragover', (e) => e.dataTransfer.types.includes('Files') && e.preventDefault());
window.addEventListener('drop', (e) => e.dataTransfer.types.includes('Files') && e.preventDefault());

async function start() {
  if (!invoke || !sess.key) return;
  try {
    applyLook(await invoke('get_settings'));
  } catch {}
  $('note-title').textContent = NOTE.title || '';
  try {
    const doc = await invoke('read_note', { key: sess.key });
    sess.md = doc.content;
    sess.version = doc.version;
  } catch (e) {
    toast(tErr(e), true);
  }
  sess.mode = sess.md.trim() ? 'read' : 'edit';
  fillEditor();
  paint();
  seen();
  if (sess.mode === 'edit') {
    ed.focus();
    placeCaret(ed.firstChild || ed);
  }

  const listen = window.__TAURI__.event.listen;
  listen('settings-changed', (e) => applyLook(e.payload));
  // 主窗口里暂停了这个任务：顶部插入「⏸ 时间」接着记
  listen('note-stamp', (e) => {
    if (e.payload !== sess.key) return;
    setMode('edit');
    if (sess.mode !== 'edit') return;
    NoteEditor.insertStamp(ed, sess);
    ed.focus();
    placeCaret(sess.stamp.nextSibling);
    $('note-scroll').scrollTop = 0;
  });
  // 任务在主窗口被删除：笔记已随之删除，直接关窗
  listen('note-deleted', (e) => {
    if (e.payload !== sess.key) return;
    gone = true;
    win?.destroy();
  });
  // agent 通过 MCP 改写了这篇笔记
  listen('note-changed', (e) => {
    if (e.payload === sess.key) queue = queue.then(() => reload(false));
  });
}

setLang('zh');
syncUi();
start();

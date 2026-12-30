import { $, ask, error, key, nameOf, state } from './state.js';
import { button, element, film, languageName, languages, nearEnd, options } from './dom.js';
import { ofKind, question, size, titled } from './fetch.js';
import { drawFilm } from './works.js';

const list = $('#folder .list');
const from = $('#from');
const into = $('#to');
const kinds = ['listen', 'translate'];
const selects = { listen: $('#listen-model'), translate: $('#translate-model') };
let current;
// 말 목록을 마지막으로 채운 때의 모습
let spoken;
// 이 창에서 마지막에 고른, 영상에서 쓰는 말
let said;
// 설정의 영상에서 쓰는 말. 바꾸면 창에서 골랐던 것은 잊는다.
let usual;
// 이 창에서 마지막에 고른 번역할 말
let chosen;
// 줄에서 고른 AI. 쓰는 것은 "자막 만들기"를 누를 때 바꾼다.
let rowModel = {};
let usingNow;
let chooseFolder;

const todo = () => $('input[name=todo]:checked').value.split(' ');

function model(kind) {
  const all = state.overview.progress.models.all.filter(m => m.kind === kind);
  return all.find(m => m.name === rowModel[kind]) || all.find(m => m.using);
}

function label(entry, unfit) {
  if (unfit) return titled(entry);
  if (!entry.fits) return titled(entry) + ' · 이 그래픽카드에는 큽니다';
  if (entry.state === 'ready') return titled(entry);
  if (state.overview.settings.fetching.includes(entry.name)) return titled(entry) + ' · 받는 중';
  return titled(entry) + ' · 받기 ' + size(entry.size);
}

function modelChoices() {
  const models = state.overview.progress.models;
  const now = JSON.stringify([state.revision, ...models.all.filter(m => m.using).map(m => m.name)]);
  if (usingNow !== now) {
    usingNow = now;
    rowModel = {};
  }
  for (const kind of kinds) {
    const select = selects[kind];
    const rows = ofKind(models, kind).map(m =>
      [label(m, models.unfit), m.name, !m.fits && !models.unfit]);
    // 펼친 목록이 닫히지 않게 바뀔 때만 채운다.
    const signature = JSON.stringify(rows);
    if (select.dataset.rows !== signature) {
      select.dataset.rows = signature;
      select.replaceChildren(...rows.map(([text, name, disabled]) => {
        const option = new Option(text, name);
        option.disabled = disabled;
        return option;
      }));
    }
    select.value = model(kind)?.name;
    $('.order').classList.toggle('no-' + kind, !rows.length);
  }
}

// 고를 수 있는 말은 듣는 AI, 번역만 할 때는 번역하는 AI 가 정한다.
function spokenLanguages() {
  const kind = todo().includes('listen') ? 'listen' : 'translate';
  const entry = model(kind);
  const codes = entry?.languages || [];
  const { settings } = state.overview;
  if (usual !== settings.spoken) {
    usual = settings.spoken;
    said = null;
  }
  const signature = JSON.stringify([state.revision, codes, usual]);
  if (spoken !== signature) {
    spoken = signature;
    languages(from, codes, codes.includes(said) ? said : usual);
  }
  const only = $('#only');
  // 자동으로 해 두었는데 말을 알아내지 못하는 AI 면, 골라 둔 말이 맞는지 보게 한다.
  const guess = codes.length > 1 && !codes.includes(said || usual);
  only.hidden = kind !== 'listen' || (codes.length !== 1 && !guess);
  if (guess) {
    only.textContent = '이 AI는 어느 말인지 알아내지 못합니다. 영상에서 쓰는 말이 맞는지 보세요.';
  } else if (!only.hidden) {
    // 받침이 있으면 "은"
    const particle = (entry.title.charCodeAt(entry.title.length - 1) - 0xac00) % 28 ? '은 ' : '는 ';
    only.textContent = entry.title + particle + from.options[0].text + '만 알아듣습니다.';
  }
}

export function drawOrder() {
  if (!state.overview) return;
  const before = into.value;
  options(into, state.overview.translate_languages, chosen || state.overview.settings.language);
  if (current && !$('#folder').hidden && into.value !== before) refreshAll();
  modelChoices();
  spokenLanguages();
  const { unfit } = state.overview.progress.models;
  $('#unfit-note').hidden = !unfit;
  $('#unfit-note').textContent = unfit ? '자막을 만들 수 없는 PC입니다. ' + unfit : '';
  orderButton();
}

// 답을 기다리는 폴더에서는 다시 누르지 못한다.
function orderButton() {
  $('#order').textContent = current?.busy ? '영상 찾는 중…' : '자막 만들기';
  $('#order').disabled = current?.busy || !current?.entries.some(e => !e.box.disabled) || !from.value ||
    !!state.overview.progress.models.unfit;
}

function child(name, { inside } = current) {
  return inside ? inside + '/' + name : name;
}

function summary() {
  const { entries, more, all } = current;
  const videos = entries.filter(entry => !entry.file.dir);
  // 번역할 말의 자막만 센다.
  const subs = videos.filter(({ file }) => file.translated);
  const picked = entries.filter(entry => entry.box.checked);
  const dirs = picked.filter(entry => entry.file.dir).length;
  const count = picked.length - dirs;
  const total = videos.length + '편' + (more ? ' 이상' : '');
  $('#folder header p').textContent = videos.length ?
    total + ' 가운데 ' + subs.length + '편에 ' + languageName(into.value) + ' 자막이 있습니다' : '';
  const selectable = entries.filter(e => !e.box.disabled).length;
  const marked = picked.length && picked.length === selectable && (!more || all);
  $('#selected').textContent = all && more ? (marked ? '전체 선택' : '일부 제외') :
    [dirs && '폴더 ' + dirs + '개', count && count + '편'].filter(Boolean).join(' · ') || '폴더 전체';
  $('#mark').textContent = marked ? '선택 해제' : '모두 고르기';
  $('#mark').onclick = () => markAll(!marked);
  $('#mark').disabled = !selectable;
  orderButton();
  if (!current.inside) {
    const badge = $('#folder-' + current.id + ' b');
    if (badge) badge.textContent = videos.length ? videos.length + (more ? '+' : '') : '';
  }
}

export function markAll(checked) {
  current.all = checked;
  for (const { box } of current.entries) box.checked = checked && !box.disabled;
  summary();
}

function append(file) {
  const video = [current.id, child(file.name)];
  const id = key(video);
  const size = file.size < 1e9 ? Math.ceil(file.size / 1e6) + ' MB' : (file.size / 1e9).toFixed(2) + ' GB';
  const row = film(file.name, file.name + ' · ' + size);
  const box = element('input');
  box.type = 'checkbox';
  box.setAttribute('aria-label', file.name);
  box.disabled = file.dir && !file.can_open;
  box.checked = current.all && !box.disabled;
  box.onchange = () => {
    if (!current.entries.some(e => e.box.checked)) current.all = false;
    summary();
  };
  row.firstElementChild.append(box);
  const entry = { row, box, file, video };
  if (file.dir) {
    const open = button(file.name, () => openFolder(current.id, video[1]), 'quiet name');
    open.disabled = box.disabled;
    open.title = file.name;
    row.querySelector('.name').replaceWith(open);
    row.querySelector('.lanes').hidden = true;
    row.querySelector('.status').textContent = box.disabled ? '열 수 없는 폴더' : '폴더';
  } else {
    row.querySelector('.name').onclick = () => box.click();
    drawFilm(row, state.works.get(id), file);
    current.films.set(id, entry);
  }
  current.entries.push(entry);
  list.append(row);
}

// 답이 오는 사이에 번역할 말을 바꿨으면 다시 묻는다.
async function browse(page, skip) {
  const to = into.value;
  const answer = await ask({ browse: { place: page.place, skip, to: to || null } });
  return to === into.value ? answer : browse(page, skip);
}

async function load() {
  const page = current;
  if (page.loading || !page.more) return;
  page.loading = true;
  const answer = await browse(page, page.entries.length);
  if (page !== current) return;
  page.loading = false;
  if (!answer) {
    page.more = false;
    list.append(button('다시 읽기', () => openFolder(page.id, page.inside)));
    return;
  }
  page.more = answer.list.more;
  answer.list.rows.forEach(append);
  if (!page.entries.length) list.append(element('p', '영상이 없습니다'));
  summary();
}

list.onscroll = () => {
  if (nearEnd(list)) load();
};

export function openFolder(id, inside = '') {
  const { path } = state.overview.settings.folders.find(f => f.id === id);
  current = {
    id, path, inside, place: { folder: [id, inside] }, films: new Map(),
    entries: [], more: true, all: false,
  };
  list.replaceChildren();
  list.scrollTop = 0;
  $('#redo').checked = false;
  $('#folder h1').textContent = nameOf(inside || path);
  $('#folder h1').title = inside || path;
  $('#up').hidden = !inside;
  $('#up').onclick = () => openFolder(id, inside.split('/').slice(0, -1).join('/'));
  summary();
  load();
}

export function upFolder() {
  if (current.inside) $('#up').click();
  else markAll(false);
}

// 끝난 영상이 있는 쪽만 다시 읽어 자막 표시를 바꾼다.
async function refresh(page, skip) {
  const answer = await browse(page, skip);
  if (!answer || current !== page) return;
  for (const file of answer.list.rows) {
    const id = key([page.id, child(file.name)]);
    const entry = page.films.get(id);
    if (entry) {
      entry.file = file;
      drawFilm(entry.row, state.works.get(id), file);
    }
  }
  summary();
}

function refreshAll() {
  for (let skip = 0; skip < current.entries.length; skip += 200) refresh(current, skip);
}

// 설정에서 돌아왔다. 고른 것은 두고 표시만 다시 읽는다. 위치를 바꾼 폴더는 새로 연다.
export function returnFolder() {
  const { path } = state.overview.settings.folders.find(f => f.id === current.id);
  if (current.path !== path) return openFolder(current.id);
  summary();
  refreshAll();
}

into.onchange = () => {
  chosen = into.value;
  refreshAll();
};

export function drawFolder(delta) {
  const folder = state.overview.settings.folders.find(f => f.id === current.id);
  if (delta.reconnect || current.path !== folder.path) return openFolder(current.id, current.inside);
  const pages = new Set();
  for (const id of delta.changed) {
    const entry = current.films.get(id);
    if (!entry) continue;
    const work = state.works.get(id);
    if (!work) pages.add(Math.floor(current.entries.indexOf(entry) / 200) * 200);
    drawFilm(entry.row, work, entry.file);
  }
  for (const skip of pages) refresh(current, skip);
}

async function order() {
  const page = current;
  const steps = todo();
  const redo = $('#redo').checked;
  const language = from.value;
  const to = steps.includes('translate') ? into.value || null : null;
  // 영상의 말과 번역할 말이 같으면 번역하지 않는다.
  const used = steps.filter(kind => kind === 'listen' || language !== to).map(model).filter(Boolean);
  const { fetching } = state.overview.settings;
  const wanted = used.filter(m => m.state !== 'ready' && !fetching.includes(m.name));
  if (wanted.length) {
    const answer = await question(wanted);
    if (answer === 'disk') chooseFolder('models');
    if (answer !== 'yes' || page !== current) return;
  }
  page.busy = true;
  orderButton();
  try {
    await send(page, used, { todo: steps, redo, from: language, to });
  } finally {
    page.busy = false;
    orderButton();
  }
}

async function send(page, used, rest) {
  const marked = page.entries.filter(entry => entry.box.checked);
  let targets = [page.place];
  if (marked.length && !(page.all && page.entries.every(e => e.box.disabled || e.box.checked))) {
    targets = marked.map(e => e.file.dir ? { folder: e.video } : { video: e.video });
    // 모두 고르고 일부를 뺀 경우에만 아직 안 본 쪽의 이름도 필요하다.
    let skip = page.entries.length;
    let more = page.all && page.more;
    while (more) {
      const answer = await browse(page, skip);
      if (!answer) return;
      for (const file of answer.list.rows) {
        if (file.dir && !file.can_open) continue;
        targets.push({ [file.dir ? 'folder' : 'video']: [page.id, child(file.name, page)] });
      }
      skip += answer.list.rows.length;
      more = answer.list.more;
    }
  }
  for (const entry of used) {
    if (!entry.using && !await ask({ set: { [entry.kind]: entry.name } })) return;
  }
  const answer = await ask({ order: { targets, ...rest } });
  if (!answer) return;
  if (answer.note) error(answer.note, true);
  if (page === current) {
    markAll(false);
    $('#redo').checked = false;
  }
}

// `pick` 은 폴더 고르기 화면을 연다.
export function initOrder(pick) {
  chooseFolder = pick;
  $('#order').onclick = order;
  from.onchange = () => {
    said = from.value;
  };
  for (const kind of kinds) {
    selects[kind].onchange = () => {
      rowModel[kind] = selects[kind].value;
      drawOrder();
    };
  }
  for (const radio of document.querySelectorAll('input[name=todo]')) radio.onchange = drawOrder;
}

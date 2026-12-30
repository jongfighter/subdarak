import { $, key, resting, state, nameOf, translates } from './state.js';
import { actions, element, film, languageName, nearEnd } from './dom.js';
import { drawProblem, finished, fullPath, problemRow, reveal } from './problems.js';

export const verbs = { listen: '전사 중', translate: '번역 중' };

// 그 영상을 지금 하는 것: 이 PC 나 도와주는 PC
function doing(video) {
  const { now, helpers } = state.overview.progress;
  return [now, ...helpers.map(helper => helper.now)].find(n => n && key(n[0]) === key(video));
}

export function percentages(work, file) {
  const now = work && doing(work.video);
  return ['listen', 'translate'].map(kind => {
    if (now?.[1] === kind) {
      return Math.round(now[2] * 100);
    }
    if (work?.done.includes(kind)) return 100;
    if (work?.todo.includes(kind)) return 0;
    return (kind === 'listen' ? file?.source : file?.translated) ? 100 : 0;
  });
}

function status(work, file) {
  if (!work) {
    if (file.translated) return '자막 있음';
    return file.source || file.subtitle ? '다른 말 자막만 있음' : '';
  }
  if (work.state.problem) return work.state.problem;
  if (work.state === 'paused') return '일시정지';
  if (work.state === 'waiting_model') return 'AI를 받으면 시작합니다';
  if (work.state === 'waiting') return '기다림, ' + state.positions.get(key(work.video)) + '번째';
  const now = doing(work.video);
  return now ? verbs[now[1]] : '준비 중';
}

export function drawFilm(row, work, file) {
  const [listen, translate] = percentages(work, file);
  row.querySelector('.listen i').style.width = listen + '%';
  row.querySelector('.translate i').style.width = translate + '%';
  const message = row.querySelector('.status');
  const target = state.mixed && translates(work) ? languageName(work.to) + '로 · ' : '';
  const spoken = work?.auto ? languageName(work.from) + '(자동) · ' : '';
  message.textContent = target + spoken + status(work, file);
  message.classList.toggle('bad', !!work?.state.problem);
  row.classList.toggle('dim', !work && file.translated);
  actions(row.querySelector('.actions'), work?.can || [], { video: work?.video });
}

const list = $('#queue .list');
const rows = new Map();
let limit;
let problemsOnly;

function group() {
  const heading = element('div', null, 'group');
  heading.append(element('span', null, 'clip'), element('small'), element('div', null, 'actions'));
  return heading;
}

function drawGroup(heading, batch) {
  const name = heading.firstElementChild;
  name.textContent = name.title = batch.name;
  const completed = batch.total - batch.left;
  heading.children[1].textContent = batch.total + '편 가운데 ' + completed + '편 됨';
  actions(heading.lastElementChild, batch.can, { batch: batch.id });
}

function arrangeWorks(place) {
  const { batches, works } = state.overview;
  const groups = new Map(batches.map(batch => [batch.id, batch]));
  let previous;
  for (const work of works.slice(0, limit)) {
    const batch = groups.get(work.batch);
    const id = key(work.video);
    if (batch && batch !== previous) {
      drawGroup(place('group/' + batch.id + '/' + id, group), batch);
    }
    previous = batch;
    place(id, () => {
      const row = film(nameOf(work.video[1]), work.video[1]);
      drawFilm(row, work);
      return row;
    });
  }
}

// 다른 PC 의 파일은 여기서 열 수 없다.
function madeRow(video) {
  const row = film(nameOf(video[1]), fullPath(video));
  row.classList.add('made');
  for (const part of row.querySelectorAll('.lanes, .status')) part.remove();
  if (!state.overview.host) row.querySelector('.actions').append(reveal(video));
  return row;
}

function arrangeMade(place) {
  const made = state.overview.made || [];
  if (!made.length) return;
  place('group/made', () => {
    const node = element('div', null, 'group');
    node.append(element('span', '최근에 만든 자막'));
    return node;
  });
  for (const video of made) place('made/' + key(video), () => madeRow(video));
}

// 자막을 다 만들지 못한 것을 먼저, 만들었지만 빈 곳이 있는 것을 나중에 보인다.
function arrangeProblems(place) {
  const problems = state.overview.works.filter(work => work.state.problem);
  let left = limit;
  for (const [id, title, members] of [
    ['failed', '자막을 다 만들지 못한 영상', problems.filter(work => !finished(work))],
    ['holes', '자막은 만들었지만 빈 곳이 있는 영상', problems.filter(finished)],
  ]) {
    const shown = members.slice(0, left);
    if (!shown.length) continue;
    left -= shown.length;
    const heading = place('group/' + id, () => {
      const node = element('div', null, 'group');
      node.append(element('span', title, 'clip'), element('small'));
      return node;
    });
    heading.lastElementChild.textContent = members.length + '편';
    for (const work of shown) place(key(work.video), () => problemRow(work));
  }
}

function arrange() {
  const order = new Set();

  function place(id, create) {
    let row = rows.get(id);
    if (!row) {
      row = create();
      rows.set(id, row);
    }
    order.add(id);
    return row;
  }

  if (problemsOnly) arrangeProblems(place);
  else {
    arrangeWorks(place);
    // 긴 목록은 끝까지 내려온 뒤에 잇는다.
    if (limit >= state.works.size) arrangeMade(place);
  }
  if (!order.size) {
    place('empty', () => element('p', problemsOnly ? '문제가 없습니다' : '할 일이 없습니다'));
  }
  for (const [id, row] of rows) {
    if (!order.has(id)) {
      row.remove();
      rows.delete(id);
    }
  }
  let cursor = list.firstElementChild;
  for (const id of order) {
    const row = rows.get(id);
    if (row !== cursor) list.insertBefore(row, cursor);
    cursor = row.nextElementSibling;
  }
}

export function drawQueue(delta) {
  const { stop, progress } = state.overview;
  // 이 PC 가 쉬어도 도와주는 PC 는 일한다.
  const halted = stop || resting(state.overview) && !progress.helpers.some(helper => helper.now);
  const left = state.works.size - state.problems;
  $('#queue header p').textContent = problemsOnly ? '이유를 보고 다시 시도하거나 목록에서 빼세요' :
    halted ? '멈춰 있습니다' : left ? '위에서부터 차례로 합니다' : '';
  if (delta.batches || delta.reordered || delta.made) arrange();
  for (const id of delta.changed) {
    if (rows.has(id) && state.works.has(id)) {
      (problemsOnly ? drawProblem : drawFilm)(rows.get(id), state.works.get(id));
    }
  }
}

export function openQueue(problems) {
  problemsOnly = problems;
  limit = 200;
  rows.clear();
  list.replaceChildren();
  $('#queue h1').textContent = problems ? '문제' : '하는 일';
  drawQueue({ reordered: true, changed: [] });
}

list.onscroll = () => {
  const total = problemsOnly ? state.problems : state.works.size;
  if (limit < total && nearEnd(list)) {
    limit += 200;
    arrange();
  }
};

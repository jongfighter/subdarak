// AI 를 받는 일: 시작할 때 한 번 묻는 창과, 받는 동안의 위쪽 칸.
import { $, ask, state } from './state.js';
import { element, linked } from './dom.js';

export const size = bytes =>
  bytes >= 1e9 ? (bytes / 1e9).toFixed(1) + 'GB' : Math.ceil(bytes / 1e6) + 'MB';
export const titled = model => model.title + (model.recommended ? ' (권장)' : '');
// 큰 것부터 보인다.
export const ofKind = (models, kind) =>
  models.all.filter(model => model.kind === kind).sort((a, b) => b.size - a.size);
const left = list => list.reduce((sum, model) => sum + Math.max(model.size - model.received, 0), 0);
const short = (need, free) => free != null && need > free;
const shortage = (need, free) =>
  '자리가 모자랍니다. ' + size(need) + '가 필요한데 ' + size(free) + ' 남았습니다.';

const dialog = $('#question');
const go = dialog.querySelector('.go');

// 일이나 돈벌이에 쓰려면 등록해야 하는 AI도 있다. 받기 전에 알린다.
function named({ title, about, detail: { maker, licence } }) {
  const node = element('div');
  node.append(element('b', title), element('small', about),
    linked(element('small'), [maker, licence].filter(Boolean).join(' · ')));
  return node;
}

// 답은 'yes'(받고 시작), 'disk'(다른 디스크 고르기), ''(취소).
export function question(wanted) {
  const { free } = state.overview.progress.models;
  const need = left(wanted);
  const full = short(need, free);
  dialog.querySelector('.wanted').replaceChildren(...wanted.flatMap(model => [
    element('span', model.kind === 'listen' ? '전사 (말을 글로 적기)' : '번역'),
    named(model),
    element('span', size(left([model]))),
  ]));
  const [first, second] = dialog.querySelectorAll('p');
  first.textContent = full ? shortage(need, free) : '모두 ' + size(need) + '. 100메가 인터넷이면 ' +
    Math.max(1, Math.round(need / 12.5e6 / 60)) + '분쯤 걸립니다.';
  second.textContent = '한 번만 받으면 됩니다. 다 받으면 저절로 시작합니다.\n' +
    '받아서 쓰면 각 AI의 라이선스가 적용됩니다.';
  second.hidden = full;
  go.textContent = full ? '다른 디스크 고르기' : '받고 시작';
  go.value = full ? 'disk' : 'yes';
  dialog.returnValue = '';
  dialog.showModal();
  go.focus();
  return new Promise(resolve => { dialog.onclose = () => resolve(dialog.returnValue); });
}

export function closeQuestion() {
  dialog.close('');
}

function time(seconds) {
  if (seconds == null) return '남은 시간 계산 중';
  if (seconds < 60) return '약 ' + seconds + '초 남음';
  return '약 ' + Math.ceil(seconds / 60) + '분 남음';
}

const box = $('#fetch');
const heading = box.querySelector('b');
const reason = box.querySelector('small');
const bar = box.querySelector('progress');
const control = box.querySelector('button');

// 받기를 그만두었거나 실패한 뒤에 다시 받을 것
function unfinished(all) {
  const kinds = new Set(state.overview.works
    .filter(work => work.state === 'waiting_model')
    .flatMap(work => work.todo.filter(kind => !work.done.includes(kind))));
  return all.filter(model => model.using && kinds.has(model.kind) && model.state !== 'ready');
}

export function drawFetch(page, pick) {
  const models = state.overview?.progress.models;
  if (!state.connected || page === 'picker' || !models?.all.length) {
    box.hidden = true;
    return;
  }
  const { all, free, left_seconds, trouble, unfit } = models;
  const { fetching } = state.overview.settings;
  const running = fetching.length > 0;
  const rows = running ? all.filter(model => fetching.includes(model.name)) : unfinished(all);
  box.hidden = !rows.length;
  if (box.hidden) return;

  const total = rows.reduce((sum, model) => sum + model.size, 0);
  const need = left(rows);
  const full = !running && short(need, free);
  const failure = running ? null : rows.find(model => model.state.failed)?.state.failed;
  // 자막을 만들 수 없는 PC 에서는 까닭만 보인다.
  const stuck = !running && !!unfit;
  heading.textContent = running ?
    'AI를 받는 중 · ' + size(total - need) + ' / ' + size(total) + ' · ' + time(left_seconds) :
    stuck ? unfit :
    full ? shortage(need, free) :
    failure ? 'AI를 받지 못했습니다' : 'AI를 받아야 기다리는 영상을 시작합니다 · ' + size(need);
  // 자리가 모자란 까닭은 위의 글이 이미 말한다.
  const why = running ? trouble : stuck || full ? null : failure;
  reason.hidden = !why;
  reason.textContent = why || '';
  bar.hidden = !running;
  bar.max = total;
  bar.value = total - need;
  control.hidden = stuck;
  control.textContent = running ? '그만두기' :
    full ? '다른 디스크 고르기' : failure ? '다시 받기' : '받기';
  control.title = running ? '받던 파일을 지웁니다' : '';
  control.classList.toggle('go', !running);
  // 두 번 누르기의 둘째는 바뀐 단추(그만두기)에 닿지 않는다.
  control.onclick = event => {
    if (event.detail > 1) return;
    if (full) pick('models');
    else ask(running ? 'stop_download' : { download: rows.map(model => model.name) });
  };
}

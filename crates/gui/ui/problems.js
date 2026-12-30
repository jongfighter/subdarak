// 문제 화면의 한 줄: 이름, 까닭, 폴더 위치, 버튼
import { ask, error, key, nameOf, state } from './state.js';
import { actions, button, element, languages } from './dom.js';

const { core } = window.__TAURI__;
const agent = navigator.userAgent;
const revealName = agent.includes('Windows') ? '탐색기에서 보기' :
  agent.includes('Mac') ? 'Finder에서 보기' : '폴더에서 보기';

// 다 만든 영상은 다시 시도할 것이 없다.
export const finished = work => !work.can.includes('retry');

const rootOf = ([id]) => state.overview.settings.folders.find(folder => folder.id === id)?.path;

// 영상이 든 폴더. Windows 의 경로는 `\` 로 잇는다.
function place(video) {
  const root = rootOf(video);
  if (!root) return '';
  const inside = video[1].split(/[\\/]/).slice(0, -1).join('/');
  const path = inside ? root.replace(/[\\/]$/, '') + '/' + inside : root;
  return root.includes('\\') ? path.replaceAll('/', '\\') : path;
}

// 영상의 전체 경로
export function fullPath(video) {
  const folder = place(video);
  if (!folder) return video[1];
  return folder.replace(/[\\/]$/, '') + (folder.includes('\\') ? '\\' : '/') + nameOf(video[1]);
}

export function reveal(video) {
  return button(revealName, () => {
    core.invoke('reveal', { folder: rootOf(video) || '', file: video[1] })
      .catch(reason => error(String(reason)));
  });
}

// 말을 알아내지 못한 영상: 말을 골라 그 영상만 다시 시킨다.
function again(id) {
  const box = element('div', null, 'again');
  const select = element('select');
  select.setAttribute('aria-label', '영상에서 쓰는 말');
  const { listen_languages, settings } = state.overview;
  languages(select, listen_languages.filter(code => code !== 'auto'), settings.spoken);
  box.append(select, button('이 말로 다시', () => {
    const { video, todo, to } = state.works.get(id);
    ask({ order: { targets: [{ video }], todo, redo: false, from: select.value, to } });
  }, ''));
  return box;
}

export function drawProblem(row, work) {
  const why = row.querySelector('.why');
  why.textContent = work.state.problem;
  why.classList.toggle('bad', !finished(work));
  const where = row.querySelector('.where');
  where.textContent = where.title = place(work.video);
  actions(row.querySelector('.actions'), work.can, { video: work.video });
  const spoken = row.querySelector('.again');
  if (!work.can.includes('spoken')) spoken?.remove();
  else if (!spoken) row.append(again(key(work.video)));
}

export function problemRow(work) {
  const row = element('div', null, 'problem');
  const name = element('span', nameOf(work.video[1]), 'name');
  name.title = work.video[1];
  const tools = element('div', null, 'tools');
  // 다른 PC 의 파일은 여기서 열 수 없다.
  if (!state.overview.host) tools.append(reveal(work.video));
  tools.append(element('div', null, 'actions'));
  row.append(name, tools, element('p', null, 'why'), element('small', null, 'where clip'));
  drawProblem(row, work);
  return row;
}

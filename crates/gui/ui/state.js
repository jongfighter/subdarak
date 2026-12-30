const { core } = window.__TAURI__;
export const $ = selector => document.querySelector(selector);
export const key = ([folder, path]) => folder + '/' + path;
export const nameOf = path => path.split(/[\\/]/).filter(Boolean).at(-1) || path;
export const state = {
  revision: 0, connected: false, overview: null, works: new Map(), positions: new Map(),
};

export const translates = work => !!work && work.todo.includes('translate') && work.from !== work.to;

// 게임에 카드를 비키느라 할 일을 두고 쉬는 중
export const resting = ({ progress, works }) =>
  progress.resting && works.some(work => !work.state.problem && work.state !== 'paused');

// `note` 면 오류가 아니라 알림이다.
export function error(message, note) {
  $('#error').hidden = !message;
  $('#error').classList.toggle('note', !!note);
  $('#error span').textContent = message || '';
}

export async function ask(request) {
  const { revision } = state;
  try {
    const result = await core.invoke('ask', { request, revision });
    if (revision === state.revision) return result;
  } catch (reason) {
    if (revision === state.revision) error(String(reason));
  }
}

function equalList(a, b) {
  return a.length === b.length && a.every((item, i) => item === b[i]);
}

function sameWork(a, b) {
  if (!a || a.batch !== b.batch || a.from !== b.from || a.auto !== b.auto || a.to !== b.to) return false;
  if (a.state !== b.state && !(a.state.problem && a.state.problem === b.state.problem)) return false;
  return equalList(a.can, b.can) && equalList(a.done, b.done) && equalList(a.todo, b.todo);
}

export function update(view) {
  const old = state.overview;
  const next = view.overview;
  const works = new Map();
  const positions = new Map();
  const changed = new Set();
  let waiting = 0;
  let problems = 0;
  let reordered = next.works.length !== old?.works.length;
  // 번역할 말이 여럿일 때만 줄에 적는다.
  const mixed = new Set(next.works.filter(translates).map(work => work.to)).size > 1;

  for (const [index, work] of next.works.entries()) {
    const id = key(work.video);
    const previous = state.works.get(id);
    if (previous?.batch !== work.batch || !!previous?.state.problem !== !!work.state.problem) reordered = true;
    // 못 만든 문제가 다 만든 문제로 바로 바뀌면 무리가 달라진다.
    if (work.state.problem && previous && !equalList(previous.can, work.can)) reordered = true;
    works.set(id, work);
    if (work.state === 'waiting' || work.state === 'waiting_model') positions.set(id, ++waiting);
    if (work.state.problem) problems++;
    if (!reordered && key(old.works[index].video) !== id) reordered = true;
    if (!sameWork(previous, work) || state.positions.get(id) !== positions.get(id) || state.mixed !== mixed) {
      changed.add(id);
    }
  }
  for (const id of state.works.keys()) if (!works.has(id)) changed.add(id);
  for (const progress of [old?.progress, next.progress]) {
    for (const now of [progress?.now, ...progress?.helpers.map(helper => helper.now) || []]) {
      if (now) changed.add(key(now[0]));
    }
  }

  const reconnect = !state.connected && view.connected;
  const settings = reconnect || JSON.stringify(old?.settings) !== JSON.stringify(next.settings) ||
    !equalList(old.translate_languages, next.translate_languages) || old.games !== next.games;
  const batches = JSON.stringify(old?.batches) !== JSON.stringify(next.batches);
  const made = JSON.stringify(old?.made) !== JSON.stringify(next.made);
  Object.assign(state, view, { works, positions, problems, mixed });
  return { reconnect, settings, changed, reordered, batches, made };
}

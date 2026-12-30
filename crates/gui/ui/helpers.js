import { $, ask, state } from './state.js';
import { element } from './dom.js';

const rows = new Map();
let shown;

function note(helper) {
  if (!helper) return [];
  const { state: at, now } = helper;
  if (at.waiting) {
    const number = element('strong', String(at.waiting).padStart(4, '0'));
    return ['허용을 기다립니다. 그 PC에 보이는 숫자 ', number];
  }
  return [helper.why || {
    disconnected: '연결되지 않습니다. 그 PC가 켜져 있는지, ‘다른 PC에서 제어’가 켜져 있는지 확인하세요',
    busy: '그 PC가 쉬고 있거나 자기 일을 합니다',
    no_model: '그 PC에 쓸 AI가 없거나 자막을 만들 수 없는 PC입니다',
    unheard: '그 PC의 전사 AI로는 이 영상을 할 수 없습니다. 자동이면 ‘여러 언어 전사’가 필요합니다',
    ready: now ? '돕는 중' : '도울 수 있습니다',
    other: '이 창의 subdarak이 옛 판이라 상태를 알 수 없습니다. 이 PC에서 업데이트하세요',
  }[at]];
}

function create(id) {
  const row = element('div', null, 'helper');
  const label = element('label');
  const box = element('input');
  box.type = 'checkbox';
  label.append(box, element('span'));
  row.append(label, element('small'));
  box.onchange = async () => {
    const { helpers } = state.overview.settings;
    const { name, address } = rows.get(id).pc;
    const next = box.checked ? [...helpers, { id, name, address }] : helpers.filter(p => p.id !== id);
    if (!await ask({ set: { helpers: next } })) box.checked = !box.checked;
  };
  return { row };
}

// 창이 아는 PC 와 찾은 PC 에서 지금 보는 PC 를 뺀다. 켜 둔 PC 는 안 보여도 끌 수 있게 남는다.
export function drawHelpers(pcs) {
  if (!state.connected) return;
  const { settings, progress, host } = state.overview;
  const all = new Map();
  for (const pc of [...pcs, ...settings.helpers]) {
    if (pc.id && pc.id !== host?.id && !all.has(pc.id)) all.set(pc.id, pc);
  }
  const sorted = [...all.values()]
    .sort((a, b) => a.name.localeCompare(b.name, 'ko') || a.id.localeCompare(b.id));
  for (const pc of sorted) {
    if (!rows.has(pc.id)) rows.set(pc.id, create(pc.id));
    const entry = rows.get(pc.id);
    entry.pc = pc;
    const [label, status] = entry.row.children;
    label.title = pc.name + ' · ' + pc.address;
    label.lastElementChild.textContent = pc.name;
    label.firstElementChild.checked = settings.helpers.some(p => p.id === pc.id);
    status.replaceChildren(...note(progress.helpers.find(h => h.id === pc.id)));
  }
  // 자막을 만들 수 없는 PC 는 일을 나눠 줄 수도 없다.
  $('#sharing').hidden = !!progress.models.unfit;
  const order = JSON.stringify(sorted.map(pc => pc.id));
  if (shown === order) return;
  shown = order;
  $('#helpers').replaceChildren(...sorted.map(pc => rows.get(pc.id).row));
}

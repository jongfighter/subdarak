import { $, error, state, update } from './state.js';
import { button, element } from './dom.js';
import { drawHelpers } from './helpers.js';
import { drawUpdate } from './update.js';

const { core, event } = window.__TAURI__;
let known = [];
let found = [];
let current = null;
let lastList;
let lastFound;
let looked = false;
let scanning = false;
let next;
let draw;
let reset;

// 주소만 적은 PC 는 번호를 알기 전까지 주소와 포트로 맞춘다.
const full = address => address.includes(':') ? address : address + ':45831';
const same = (a, b) => a.id && b.id ? a.id === b.id : full(a.address) === full(b.address);

function title() {
  return current?.name || '이 PC';
}

async function remove(pc) {
  try {
    await core.invoke('remove', { id: pc.id });
    known = known.filter(p => p.id !== pc.id);
    if (pc.id === current?.id) select(known[0] || null);
    else list();
  } catch (reason) {
    error(String(reason));
  }
}

function choice(pc, ...notes) {
  const name = pc?.name || '이 PC';
  const item = button('', () => select(pc), 'pc');
  item.title = pc ? name + ' · ' + pc.address : name;
  item.append(element('span', name, 'clip'), ...notes);
  return item;
}

// 왼쪽에는 연결해 본 PC 만 있다. PC 가 하나면 아무것도 없다.
function list() {
  const several = known.length > 0 || current !== null;
  $('#several').hidden = $('#current b').hidden = !several;
  $('#current').hidden = !several && !$('#current small').textContent;
  $('#current b').textContent = $('#current b').title = title();
  $('#picker header p').textContent = title() + '의 디스크에서 고릅니다';
  drawUpdate();
  drawFound();
  drawHelpers([...known, ...found]);
  const rows = [];
  function add(pc, saved) {
    const active = pc && current ? same(pc, current) : pc === current;
    const reached = active ? state.connected || state.waiting : pc && found.some(p => same(p, pc));
    const status = active && state.waiting ? '허용 대기' : saved && !reached ? 'disconnected' : '';
    rows.push({ pc, active, status, saved });
  }
  add(null, false);
  for (const pc of known) add(pc, true);
  if (current && !rows.some(r => r.active)) add(current, false);
  const signature = JSON.stringify(rows);
  if (lastList === signature) return;
  lastList = signature;
  const names = rows.map(({ pc }) => pc?.name);
  $('#pcs').replaceChildren(...rows.map(({ pc, active, status, saved }) => {
    const row = element('div');
    const choose = choice(pc);
    if (status) choose.append(element('small', status));
    if (pc && names.indexOf(pc.name) !== names.lastIndexOf(pc.name)) {
      choose.append(element('small', pc.address, 'address'));
    }
    if (active) choose.setAttribute('aria-current', 'true');
    row.append(choose);
    if (saved) {
      const drop = button('×', () => remove(pc), 'quiet');
      drop.title = pc.name + ' 목록에서 빼기';
      drop.setAttribute('aria-label', drop.title);
      row.append(drop);
    }
    return row;
  }));
}

function drawFound() {
  const others = found.filter(pc =>
    !known.some(p => same(p, pc)) && !(current && same(current, pc)));
  const signature = JSON.stringify([looked, others]);
  if (lastFound === signature) return;
  lastFound = signature;
  $('#found').replaceChildren(...others.map(pc => choice(pc, element('small', pc.address))));
  if (!others.length) {
    $('#found').append(element('p', looked ?
      '찾은 PC가 없습니다. 그 PC에서 ‘다른 PC에서 제어’를 켜면 보입니다. 주소를 직접 적어도 됩니다.' : '같은 망의 PC를 찾는 중입니다'));
  }
}

function pending(heading, message, number) {
  $('#controls').hidden = $('#knock').hidden = $('.band').hidden = true;
  $('main').classList.add('offline');
  $('#startup').hidden = false;
  $('#startup h1').textContent = heading;
  $('#startup p').textContent = message;
  $('#number').hidden = !number;
  $('#number').textContent = number || '';
  $('#current small').textContent = '';
  $('#startup button').textContent = '다시 연결';
  $('#startup button').hidden = true;
}

async function select(pc) {
  const revision = ++state.revision;
  current = pc;
  state.connected = false;
  state.waiting = null;
  reset();
  pending(pc ? 'subdarak에 연결하는 중입니다' : 'subdarak을 켜는 중입니다', '');
  list();
  try {
    await core.invoke('select_pc', { pc, revision });
  } catch (reason) {
    if (revision !== state.revision) return;
    pending('subdarak에 연결하지 못했습니다', String(reason));
    $('#startup button').hidden = false;
  }
}

async function receive({ payload: { revision, view } }) {
  if (revision !== state.revision) return;
  const delta = update(view);
  if (!view.connected) {
    if (view.waiting) {
      const where = title() + '에서 이 프로그램을 열면 같은 숫자가 보입니다.';
      pending('연결을 허용해 주세요', where + ' 숫자가 같으면 ‘허용’을 누르세요.', view.waiting);
    } else if (current) {
      pending('disconnected', view.warning || '다시 연결되면 보던 화면이 열립니다.');
    } else {
      // 이 PC에서만 다시 켤 수 있다.
      pending('subdarak이 꺼졌습니다', '하던 일은 이어서 합니다');
      $('#startup button').textContent = '다시 켜기';
      $('#startup button').hidden = false;
    }
    list();
    return;
  }
  $('main').classList.remove('offline');
  $('#startup').hidden = true;
  $('#controls').hidden = $('.band').hidden = false;
  $('#current small').textContent = view.warning || '';
  draw(delta);
  if (delta.reconnect && view.overview.host) {
    const saved = await core.invoke('known');
    if (revision !== state.revision) return;
    known = saved;
    current = known.find(p => p.id === view.overview.host.id) || current;
  }
  list();
}

// 연결해 본 PC 가 있거나 "고급 설정"이 열려 있을 때만 망을 살핀다.
async function scan() {
  if (scanning) return;
  scanning = true;
  clearTimeout(next);
  if (known.length || ($('#advanced').open && !$('#preferences').hidden)) {
    try {
      found = await core.invoke('discover');
      looked = true;
      list();
    } catch (reason) {
      error(String(reason));
    }
  }
  scanning = false;
  next = setTimeout(scan, 3000);
}

export async function start(render, clear) {
  draw = render;
  reset = clear;
  $('#startup button').onclick = () => select(current);
  $('#address').onsubmit = e => {
    e.preventDefault();
    const address = $('#address input').value.trim();
    if (!address) return;
    $('#address input').value = '';
    const typed = { address, name: address, id: '' };
    select([...known, ...found].find(p => same(p, typed)) || typed);
  };
  await event.listen('view', receive);
  try {
    known = await core.invoke('known');
    await select(known[0] || null);
    $('#advanced').ontoggle = scan;
    scan();
  } catch (reason) {
    error(String(reason));
  }
}

// 설정의 AI 모델 카드. 받는 동안에도 초점과 펼친 "자세히"가 남게 바뀐 곳만 고친다.
import { $, ask, state } from './state.js';
import { element, linked } from './dom.js';
import { ofKind, size, titled } from './fetch.js';

const { core } = window.__TAURI__;
const root = $('#cards');
const headings = {
  listen: '전사: 들리는 말을 글로 적습니다',
  translate: '번역: 글을 한국어나 영어로 옮깁니다',
};
const cards = new Map();
let built;

function detail({ maker, licence, page, files }) {
  const list = element('dl');
  for (const [name, value] of [
    ['만든 곳', maker], ['라이선스', licence], ['주소', page], ['파일', files.join(', ')],
  ]) {
    if (!value) continue;
    const text = name === '라이선스' ? linked(element('dd'), value) : element('dd', value);
    list.append(element('dt', name), text);
  }
  const details = element('details');
  details.append(element('summary', '자세히'), list);
  return details;
}

function card(model) {
  const node = element('div', null, 'card');
  node.setAttribute('role', 'group');
  node.setAttribute('aria-label', model.title);
  node.append(element('b'), element('p', model.about), element('span', size(model.size)),
    element('div', null, 'state'), element('small', null, 'bad'), detail(model.detail));
  return node;
}

function control(text, request, go) {
  const node = element('button', text, go ? 'go' : '');
  node.onclick = event => {
    if (event.detail < 2) ask(request);
  };
  return node;
}

const form = $('#add-model');
const field = form.querySelector('input');
const add = form.querySelector('button');
const refused = form.querySelector('.bad');

field.oninput = () => { refused.hidden = true; };
// 까닭은 위쪽 띠가 아니라 적은 칸 아래에 보인다.
form.onsubmit = async event => {
  event.preventDefault();
  const { revision } = state;
  add.disabled = field.readOnly = true;
  add.textContent = '찾는 중';
  refused.hidden = true;
  try {
    await core.invoke('ask', { request: { add_model: field.value.trim() }, revision });
    if (revision === state.revision) field.value = '';
  } catch (reason) {
    if (revision === state.revision) {
      refused.textContent = String(reason);
      refused.hidden = false;
    }
  }
  add.disabled = field.readOnly = false;
  add.textContent = '받고 쓰기';
};

// 상태 글과 누를 수 있는 것: [글, [단추]]
function parts(model, fetching, unfit) {
  const { name, kind, own, using } = model;
  const drop = ['지우기', { drop_model: name }];
  // 직접 더한 것은 안 받았거나 안 맞아도 카드를 지울 수 있다.
  const gone = own && !using ? [drop] : [];
  if (fetching.includes(name) && model.state !== 'ready') {
    const percent = Math.floor(model.received / model.size * 100) + '%';
    // 그만두기는 받기 전체를 멈추므로 위쪽 칸에만 있다.
    return [model.state === 'downloading' ? percent : '곧 받습니다', []];
  }
  if (model.using && model.state === 'ready') return ['쓰는 중', []];
  if (unfit || !model.fits) {
    const note = unfit ? '' : '이 그래픽카드에는 큽니다';
    return [note, model.state === 'ready' && !using ? [drop] : gone];
  }
  if (model.state === 'ready') return ['받아 둠', [['쓰기', { set: { [kind]: name } }], drop]];
  return ['', [['받기', { download: [name] }, true], ...gone]];
}

export function drawCards() {
  const models = state.overview.progress.models;
  $('#ai').hidden = !models.all.length;
  $('#ai-unfit').hidden = !models.unfit;
  $('#ai-unfit').textContent = models.unfit || '';

  const signature = JSON.stringify(models.all.map(m =>
    [m.name, m.kind, m.title, m.about, m.size, m.detail]));
  if (signature !== built) {
    built = signature;
    cards.clear();
    root.replaceChildren(...Object.keys(headings).flatMap(kind => [
      element('h3', headings[kind]),
      ...ofKind(models, kind).map(model => {
        const node = card(model);
        cards.set(model.name, node);
        return node;
      }),
    ]));
  }

  for (const model of models.all) {
    const node = cards.get(model.name);
    const [title, , , actions, failure] = node.children;
    title.textContent = titled(model);
    node.classList.toggle('dim', !model.fits && model.state !== 'ready');
    node.classList.toggle('using', model.using);
    failure.textContent = model.state.failed || '';
    failure.hidden = !model.state.failed;

    const [text, buttons] = parts(model, state.overview.settings.fetching, models.unfit);
    const names = buttons.map(([label]) => label).join();
    if (actions.dataset.buttons !== names) {
      const focused = actions.contains(document.activeElement);
      actions.dataset.buttons = names;
      actions.replaceChildren(element('span'), ...buttons.map(([label, request, go]) =>
        control(label, request, go)));
      if (focused) (actions.querySelector('button') || node.querySelector('summary')).focus();
    }
    actions.firstChild.textContent = text;
  }
}

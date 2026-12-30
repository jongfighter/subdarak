import { $, ask, error } from './state.js';

export function element(tag, text, className) {
  const node = document.createElement(tag);
  if (text != null) node.textContent = text;
  if (className) node.className = className;
  return node;
}

// 라이선스 글 속의 주소는 눌러서 브라우저로 연다.
export function linked(node, text) {
  const found = text.match(/(?:https:\/\/)?(?:[\w-]+\.)+[a-z]+\/[^\s()]*/i);
  if (!found) {
    node.append(text);
    return node;
  }
  const [address] = found;
  const link = element('a', address);
  link.href = 'https://' + address.replace(/^https:\/\//i, '');
  link.onclick = event => {
    event.preventDefault();
    window.__TAURI__.core.invoke('open_page', { url: link.href }).catch(reason => error(String(reason)));
  };
  node.append(text.slice(0, found.index), link, text.slice(found.index + address.length));
  return node;
}

export function button(text, click, style = 'quiet') {
  const node = element('button', text, style);
  node.onclick = click;
  return node;
}

const names = new Intl.DisplayNames('ko', { type: 'language' });
const first = ['auto', 'ja', 'en', 'ko', 'zh'];
// 'auto' 는 말 부호가 아니라서 Intl 이 받지 않는다.
export const languageName = code => code === 'auto' ? '자동' : names.of(code);
export function options(select, codes, selected) {
  select.replaceChildren(...codes.map(code => new Option(languageName(code), code)));
  if (codes.includes(selected)) select.value = selected;
}
const care = '영상 앞부분의 대사를 듣고 어느 말인지 정합니다. 앞부분에 대사가 적거나 다른 말이 섞여 있으면 잘못 고를 수 있습니다. 쓰는 말을 알면 직접 고르세요.';
export function languages(select, codes, selected) {
  options(select, first.filter(c => codes.includes(c))
    .concat(codes.filter(c => !first.includes(c)).sort((a, b) =>
      languageName(a).localeCompare(languageName(b), 'ko'))), selected);
  // 자동에 마우스를 올리면 주의할 점이 뜬다.
  for (const option of select.options) if (option.value === 'auto') option.title = care;
  select.oninput = () => { select.title = select.value === 'auto' ? care : ''; };
  select.oninput();
}

const labels = {
  pause: '일시정지', resume: '이어서', first: '먼저', cancel: '취소',
  retry: '다시 시도', skip: '목록에서 빼기',
};

export function actions(container, can, scope) {
  // 말을 골라 다시 시키는 것은 문제 화면이 따로 그린다.
  can = can.filter(action => labels[action]);
  if (scope.batch != null) can = can.filter(action => !['retry', 'skip'].includes(action));
  const available = can.join(' ');
  if (container.dataset.can === available) return;
  const index = Array.from(container.children).indexOf(document.activeElement);
  container.dataset.can = available;
  container.replaceChildren(...can.map((action, i) => {
    const target = ['retry', 'skip'].includes(action) ? scope.video : scope;
    const prefix = i === 0 && scope.batch != null ? '묶음 ' : '';
    return button(prefix + labels[action], () => ask({ [action]: target }));
  }));
  if (index >= 0) (container.children[index] || container.firstChild)?.focus();
}

// 위아래로 행을 옮기고 같은 행 안에서는 탭으로 버튼을 고른다.
export function listKeys(list) {
  const controls = 'button:enabled, input:enabled';
  list.addEventListener('keydown', e => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' || e.target.matches('select')) return;
    if (list.matches('nav')) {
      const items = [...list.querySelectorAll('button:enabled')].filter(item => !item.hidden);
      const offset = e.key === 'ArrowDown' ? 1 : -1;
      e.preventDefault();
      items[items.indexOf(e.target) + offset]?.focus();
      return;
    }
    const next = e.key === 'ArrowDown' ? 'nextElementSibling' : 'previousElementSibling';
    let row = e.target;
    while (row && row.parentElement !== list) row = row.parentElement;
    while ((row = row?.[next])) {
      const control = row.matches(controls) ? row : row.querySelector(controls);
      if (control) {
        e.preventDefault();
        control.focus();
        return;
      }
    }
  });
}

export function nearEnd(list) {
  return list.scrollHeight - list.scrollTop - list.clientHeight < 240;
}

export function film(name, title) {
  const row = $('#film').content.firstElementChild.cloneNode(true);
  const label = row.querySelector('.name');
  label.textContent = name;
  label.title = title;
  return row;
}

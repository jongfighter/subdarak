import { $, ask, state } from './state.js';
import { button, element, languages, options } from './dom.js';
import { size } from './fetch.js';

const tools = [
  ['models', '모델 폴더', ''],
  ['engine', '엔진', '비워 두면 자동으로 찾습니다'],
  ['ffmpeg', 'ffmpeg', '비워 두면 자동으로 찾습니다'],
];

for (const [key, label, placeholder] of tools) {
  const form = element('form');
  const name = element('label', label);
  const field = element('input');
  field.type = 'text';
  field.id = name.htmlFor = key;
  field.placeholder = placeholder;
  const save = element('button', '저장', 'save');
  save.disabled = true;
  field.oninput = () => {
    save.disabled = field.value === (state.overview.settings[key] || '');
  };
  form.onsubmit = async event => {
    event.preventDefault();
    const value = field.value || null;
    if (await ask({ set: { [key]: value } })) save.disabled = true;
  };
  form.append(name, field, save);
  if (key === 'models') {
    const choose = element('button', '고르기');
    choose.type = 'button';
    choose.id = 'choose-models';
    const free = element('small');
    free.id = 'free';
    form.append(choose, free);
  }
  $('#tools').append(form);
}

function line(text, ...buttons) {
  const row = element('div', null, 'option');
  const name = element('span', text, 'clip');
  name.title = text;
  row.append(name, ...buttons);
  return row;
}

const advanced = $('#advanced');
const instructions = $('#instructions');
const text = instructions.querySelector('textarea');
const [keep, restore] = instructions.querySelectorAll('button');
const style = () =>
  state.overview.settings.instructions?.trim() || state.overview.progress.models.style;

text.oninput = () => {
  keep.disabled = text.value === style();
};
instructions.onsubmit = async event => {
  event.preventDefault();
  const own = text.value.trim() === state.overview.progress.models.style ? null : text.value.trim();
  if (await ask({ set: { instructions: own || null } })) keep.disabled = true;
};
restore.onclick = async () => {
  if (await ask({ set: { instructions: null } })) keep.disabled = true;
};

// 고치는 중인 글은 두고, 그 밖에는 지금 쓰는 글을 보인다.
export function drawInstructions() {
  const { settings, progress } = state.overview;
  const follows = progress.models.style != null;
  instructions.hidden = !follows;
  $('#no-instructions').hidden = follows;
  if (follows && keep.disabled && text.value !== style()) text.value = style();
  restore.disabled = !settings.instructions?.trim();
  const { folder, free } = progress.models;
  $('#models').placeholder = folder;
  $('#free').textContent = free == null ? '' : size(free) + ' 남음';
}

export function openAdvanced(open) {
  advanced.open = open;
  if (!open) return;
  advanced.querySelector('summary').focus();
  advanced.scrollIntoView();
}

export function drawSettings(pick) {
  const { settings, listen_languages, translate_languages, games } = state.overview;
  const language = $('#language');
  options(language, translate_languages, settings.language);
  language.onchange = async () => {
    if (!await ask({ set: { language: language.value } })) language.value = settings.language;
  };
  const spoken = $('#spoken');
  languages(spoken, listen_languages, settings.spoken);
  if (!listen_languages.includes(settings.spoken)) spoken.selectedIndex = -1;
  spoken.onchange = async () => {
    if (!await ask({ set: { spoken: spoken.value } })) spoken.value = settings.spoken;
  };
  const yields = $('#yield-card');
  $('#games').hidden = !games;
  yields.checked = settings.yield_card;
  yields.onchange = async () => {
    if (!await ask({ set: { yield_card: yields.checked } })) yields.checked = settings.yield_card;
  };
  const { version } = state.overview;
  $('#version').hidden = !version;
  $('#version').textContent = 'subdarak ' + version;
  $('#choose-models').onclick = () => pick('models');
  $('#choose-models').disabled = settings.fetching.length > 0;
  const remote = $('#remote');
  remote.checked = settings.remote;
  $('#nas').hidden = !navigator.userAgent.includes('Windows');
  remote.onchange = async () => {
    if (!await ask({ set: { remote: remote.checked } })) remote.checked = settings.remote;
  };
  $('#paths').replaceChildren(...settings.folders.map(({ id, path }) =>
    line(path, button('위치 바꾸기', () => pick(id)),
      button('빼기', () => ask({ remove_folder: { id } })))));
  $('#allowed').hidden = !settings.devices.length;
  $('#devices').replaceChildren(...settings.devices.map(({ id, name }) =>
    line(name, button('빼기', () => ask({ forget: { device: id } })))));
  for (const [key] of tools) {
    const field = $('#' + key);
    if (field.form.querySelector('button').disabled) field.value = settings[key] || '';
  }
}

window.__TAURI__.core.invoke('has_tray').then(enabled => {
  const icon = navigator.userAgent.includes('Windows') ?
    '화면 오른쪽 아래의 작은 아이콘' : '화면 위의 아이콘';
  $('#tray').textContent = '창을 닫아도 계속 돕니다. 끄려면 ' + icon + ' 메뉴에서 종료를 누르세요.';
  $('#tray').hidden = !enabled;
});

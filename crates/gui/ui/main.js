import { $, error, nameOf, state } from './state.js';
import { start } from './pcs.js';
import { button, element, listKeys } from './dom.js';
import { drawBand, drawKnock } from './band.js';
import { drawFolder, drawOrder, initOrder, markAll, openFolder, returnFolder, upFolder } from './folder.js';
import { openQueue, drawQueue } from './works.js';
import { openPicker } from './picker.js';
import { closeQuestion, drawFetch } from './fetch.js';
import { drawCards } from './cards.js';
import { drawInstructions, drawSettings, openAdvanced } from './settings.js';
import { initUpdate } from './update.js';

let page = 'startup';
let folder;
let previous;
let added;
let folderList;

function home() {
  const { folders } = state.overview.settings;
  if (state.works.size) show('works');
  else if (folders.length) show('folder', folders[0].id);
  else show('first');
}

function drawFirst() {
  const { unfit } = state.overview.progress.models;
  $('#can').hidden = !!unfit;
  $('#cannot').hidden = !unfit;
  $('#cannot p').textContent = unfit || '';
}

function drawPreferences() {
  drawCards();
  drawInstructions();
}

// `keep` 이거나 설정에서 같은 폴더로 돌아오면 고른 영상을 둔다.
function show(next, id, keep) {
  error();
  keep ||= page === 'settings' && previous[0] === next && previous[1] === id;
  if (page !== 'picker' && page !== 'settings') previous = [page, folder];
  page = next;
  folder = id;
  const section = ['works', 'problems'].includes(page) ? 'queue' :
    page === 'settings' ? 'preferences' : page;
  for (const node of document.querySelectorAll('main section')) node.hidden = node.id !== section;
  $('nav .on')?.classList.remove('on');
  const active = page === 'folder' ? 'folder-' + folder : page;
  $('nav #' + active)?.classList.add('on');
  drawFetch(page, pick);
  if (page === 'folder') {
    if (keep) returnFolder();
    else openFolder(folder);
    drawOrder();
  }
  if (section === 'queue') openQueue(page === 'problems');
  if (page === 'first') drawFirst();
  if (page === 'settings') {
    drawSettings(pick);
    drawPreferences();
  }
}

function back([name, id], keep) {
  if (name === 'folder' && !state.overview.settings.folders.some(f => f.id === id)) home();
  else if (name === 'first') home();
  else show(name, id, keep);
}

function pick(move) {
  const origin = page === 'picker' ? previous : [page, folder];
  show('picker');
  openPicker(move, () => {
    added = null;
    back(origin, move === 'models');
  }, id => {
    added = id;
    openAdded();
  });
}

// 등록 답과 폴더 목록 중 나중에 온 쪽에서 연다.
function openAdded() {
  if (added == null || !state.overview.settings.folders.some(f => f.id === added)) return;
  if (page === 'picker') show('folder', added);
  added = null;
}

function navigation() {
  const { folders } = state.overview.settings;
  if (folderList === JSON.stringify(folders)) return;
  folderList = JSON.stringify(folders);
  $('#folders').replaceChildren(...folders.map(({ id, path }) => {
    const item = button('', () => show('folder', id), '');
    item.id = 'folder-' + id;
    item.append(element('span', nameOf(path), 'clip'), element('b'));
    item.title = path;
    if (folder === id) item.classList.add('on');
    return item;
  }));
  if (page === 'folder' && !folders.some(f => f.id === folder)) home();
  if (page === 'first' && folders.length) home();
}

function draw(delta) {
  $('#port').textContent = state.port ? '포트 ' + state.port : '';
  $('#works b').textContent = state.works.size;
  $('#problems b').textContent = state.problems;
  $('#problems').hidden = !state.problems && page !== 'problems';
  drawFetch(page, pick);
  drawBand();
  drawKnock();
  drawFirst();
  drawOrder();
  if (delta.settings) {
    navigation();
    if (page === 'settings') drawSettings(pick);
    openAdded();
  }
  if (page === 'startup') home();
  else if (page === 'folder') drawFolder(delta);
  else if (page === 'works' || page === 'problems') drawQueue(delta);
  else if (page === 'settings') drawPreferences();
}

$('#works').onclick = () => show('works');
$('#problems').onclick = () => show('problems');
$('#settings').onclick = () => {
  openAdvanced(false);
  show('settings');
};
$('#cannot button').onclick = () => {
  show('settings');
  openAdvanced(true);
};
initOrder(pick);
initUpdate();
$('#error button').onclick = () => error();
for (const selector of ['#add', '#first button', '#more']) $(selector).onclick = () => pick();

for (const list of document.querySelectorAll('.list, nav')) listKeys(list);
document.addEventListener('keydown', e => {
  if (!state.connected || e.target.closest('#address, textarea, dialog')) return;
  if (e.key === 'Escape') {
    if (!$('#error').hidden) error();
    else if (page === 'picker') $('#picker footer button').click();
    else if (page === 'settings') back(previous);
    else if (page === 'folder') upFolder();
  }
  if (page === 'folder' && (e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'a') {
    e.preventDefault();
    markAll(true);
  }
});

start(draw, () => {
  closeQuestion();
  show('startup');
  previous = added = folderList = null;
  $('#folders').replaceChildren();
  $('#add-model .bad').hidden = true;
  $('#redo').checked = false;
  $('input[name=todo]').checked = true;
  for (const save of document.querySelectorAll('#preferences .save')) save.disabled = true;
});

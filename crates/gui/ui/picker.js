import { $, ask, state } from './state.js';
import { button, element, nearEnd } from './dom.js';

const list = $('#picker .list');
const confirm = $('#picker .go');
const cancel = $('#picker footer button');
let current;

function join(path, name) {
  const separator = path.includes('\\') ? '\\' : '/';
  return path + (path.endsWith(separator) ? '' : separator) + name;
}

async function load() {
  const page = current;
  const last = page.steps.at(-1);
  if (!last || !page.more || page.loading) return;
  page.loading = true;
  const answer = await ask({ browse: { place: { path: last.path }, skip: page.skip } });
  if (page !== current) return;
  page.loading = false;
  if (!answer) {
    page.more = false;
    return;
  }
  confirm.disabled = false;
  for (const file of answer.list.rows) {
    if (file.dir) {
      const path = join(last.path, file.name);
      const item = button(file.name, () => walk([...page.steps, { path, name: file.name }]), 'place clip');
      item.disabled = !file.can_open;
      item.title = path;
      list.append(item);
    } else {
      page.videos++;
    }
  }
  page.skip += answer.list.rows.length;
  page.more = answer.list.more;
  if (page.more && nearEnd(list)) load();
  else if (!page.more && list.children.length === 1) {
    list.append(element('p', page.videos ? '이 폴더에 영상이 있습니다' : '빈 폴더입니다'));
  }
}

list.onscroll = () => {
  if (nearEnd(list)) load();
};

async function walk(steps) {
  const page = { steps, skip: 0, more: true, videos: 0 };
  current = page;
  list.replaceChildren();
  list.scrollTop = 0;
  confirm.disabled = true;
  $('.crumb').textContent = ['디스크', ...steps.map(step => step.name)].join(' / ');
  $('.crumb').title = steps.at(-1)?.path || '';
  if (steps.length) {
    list.append(button('위로', () => walk(steps.slice(0, -1)), 'place'));
    await load();
  } else {
    const answer = await ask('disks');
    if (!answer || page !== current) return;
    for (const disk of answer.disks) {
      const item = button(disk.name, () => walk([disk]), 'place clip');
      item.title = disk.path;
      list.append(item);
    }
    if (!answer.disks.length) list.append(element('p', '연결된 디스크가 없습니다'));
  }
  if (current === page && !$('#picker').hidden) list.querySelector('button:enabled')?.focus();
}

export function openPicker(move, back, added) {
  const models = move === 'models';
  $('#picker h1').textContent = models ? 'AI를 둘 곳 고르기' : '폴더 고르기';
  cancel.onclick = back;
  confirm.textContent = move == null ? '이 폴더 더하기' : '이 위치로 바꾸기';
  confirm.onclick = async () => {
    const path = current.steps.at(-1).path;
    if (models) {
      if (await ask({ set: { models: path } })) back();
    } else if (move != null) {
      if (await ask({ move_folder: { id: move, path } })) back();
    } else {
      const answer = await ask({ add_folder: { path } });
      if (answer) added(answer.folder);
    }
  };
  walk([]);
}

import { $, error, state } from './state.js';

const { core } = window.__TAURI__;
const [notes, later, go] = $('#update').querySelectorAll('button');
let version;
let dismissed = false;
let installing = false;

// 새 판은 이 PC 의 것이라, 다른 PC 를 보거나 끊긴 화면에서도 보인다.
export function drawUpdate() {
  $('#update').hidden = !version || dismissed;
  if (!version) return;
  // 번호를 읽는 소리에 조사를 맞춘다.
  const text = installing ? '새 판을 받아 까는 중입니다. 끝나면 subdarak이 다시 열립니다' :
    state.overview?.host ?
      `이 PC의 subdarak을 ${version}${/[036]$/.test(version) ? '으로' : '로'} 업데이트할 수 있습니다` :
      `subdarak ${version}${/[2459]$/.test(version) ? '가' : '이'} 나왔습니다`;
  $('#update span').textContent = text;
  notes.hidden = later.hidden = go.hidden = installing;
}

async function look() {
  if (installing) return;
  // 이번에 묻지 못했어도 전에 안 것은 남긴다.
  version = await core.invoke('newer') || version;
  drawUpdate();
}

export function initUpdate() {
  notes.onclick = () => core.invoke('open_page',
    { url: 'https://github.com/jongfighter/subdarak/releases/latest' })
    .catch(reason => error(String(reason)));
  later.onclick = () => {
    dismissed = true;
    drawUpdate();
  };
  go.onclick = async () => {
    error();
    installing = true;
    drawUpdate();
    try {
      await core.invoke('update');
    } catch (reason) {
      installing = false;
      drawUpdate();
      error(String(reason));
    }
  };
  look();
  setInterval(look, 24 * 60 * 60 * 1000);
}

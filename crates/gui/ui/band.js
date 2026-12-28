import { $, ask, key, nameOf, resting, state } from './state.js';
import { element } from './dom.js';
import { percentages, verbs } from './works.js';

function time(seconds) {
  if (seconds == null) return '';
  return ', ' + (seconds < 60 ? seconds + '초' : Math.ceil(seconds / 60) + '분') + ' 남음';
}

const title = path => nameOf(path).replace(/\.[^.]+$/, '');

// 도와주는 PC 마다 한 줄
function drawShared(helpers) {
  $('.shared').hidden = !helpers.length;
  $('.shared').replaceChildren(...helpers.flatMap(({ name, now: [video, kind, fraction] }) => {
    const percent = Math.round(fraction * 100) + '%';
    const film = element('span', title(video[1]), 'clip');
    film.title = video[1];
    const lane = element('div', null, 'lane ' + kind);
    lane.append(element('i'));
    lane.firstChild.style.width = percent;
    return [element('b', name, 'clip'), film, element('span', verbs[kind]), lane, element('span', percent)];
  }));
}

const band = $('.band');
const control = $('#control');

export function drawBand() {
  const { progress, stop, works } = state.overview;
  const { now, left_seconds, loaded, helpers, helping } = progress;
  const rests = resting(state.overview);
  const left = works.length - state.problems;
  const halted = stop || rests;
  band.classList.toggle('stop', !!stop?.pc);
  control.hidden = !state.connected || (!left && !stop && !helping);
  control.textContent = halted ? '이어서' : '모두 일시정지';
  control.onclick = () => ask(halted ? { resume: 'all' } : { pause: 'all' });
  // 이 PC 만 쉬는 동안 도와주는 PC 까지 멈추는 단추
  $('#quiet-all').hidden = !state.connected || !!stop || !rests || !helpers.some(helper => helper.now);
  $('#quiet-all').onclick = () => ask({ pause: 'all' });
  $('.big').hidden = !state.connected || !!stop || !now;
  drawShared(state.connected && !stop ? helpers.filter(helper => helper.now) : []);

  let heading = '할 일이 없습니다';
  let detail = '';
  if (!state.connected) {
    heading = 'subdarak과 연결이 끊겼습니다';
    detail = '다시 연결되면 이어서 표시합니다';
  } else if (stop?.pc) {
    // 첫 줄은 쉬운 말, 다음 줄부터는 엔진의 말
    const [first, ...rest] = stop.pc.split('\n');
    heading = first;
    detail = rest.join(' ') || '문제를 해결한 뒤 이어서를 누르세요';
  } else if (stop) {
    heading = '모두 일시정지했습니다';
  } else if (rests) {
    heading = '다른 프로그램이 그래픽카드를 쓰는 동안 쉽니다';
    detail = '그 프로그램이 끝나면 저절로 이어서 합니다';
  } else if (now) {
    const [video, kind, fraction] = now;
    heading = title(video[1]);
    detail = verbs[kind] + time(left_seconds);
    const values = percentages(state.works.get(key(video)));
    values[kind === 'listen' ? 0 : 1] = Math.round(fraction * 100);
    $('.big .listen i').style.width = $('#heard').textContent = values[0] + '%';
    $('.big .translate i').style.width = $('#translated').textContent = values[1] + '%';
  } else if (helping) {
    heading = helping + '의 영상을 돕는 중';
  } else if (left) {
    heading = left + '편 남음';
    if (loaded) detail = (loaded === 'listen' ? '전사' : '번역') + ' 준비됨';
  } else if (state.problems) {
    detail = '문제 ' + state.problems + '편';
  }
  $('.band .title').textContent = heading;
  $('.band .title').title = heading;
  $('.band small').textContent = detail;
  $('.band small').hidden = !detail;
}

let allowed;

export function drawKnock() {
  const knock = state.knock;
  const known = knock && state.overview.settings.devices.some(d => d.id === knock[0]);
  $('#knock').hidden = !state.connected || !knock || known || allowed === JSON.stringify(knock);
  if ($('#knock').hidden) return;
  const [device, name, number] = knock;
  $('#knock span').textContent = name + '에서 연결을 요청했습니다. 숫자가 같나요?';
  $('#knock strong').textContent = String(number).padStart(4, '0');
  $('#knock button').onclick = async () => {
    if (await ask({ allow: { device } })) {
      allowed = JSON.stringify(knock);
      drawKnock();
    }
  };
}

// 가상 자료로만 창을 살펴본다. 주소 끝에 아래 낱말을 붙여 바꾼다. 쉼표로 여럿을 잇는다.
// 화면: first, stop, rest, many, error. PC: pcs, disconnected, knock.
// 나눠 하기: share 두 PC 가 돕는 중, unready 아직 못 돕는 PC 들, lend 다른 PC 를 돕는 중.
// AI: 그냥 두면 쓰는 것만 받아 둔 8GB PC, unfit 안 되는 PC, missing 하나도 없음, nospace 자리 모자람,
// partial 받는 중, failed 받기 실패, stopped 받기를 그만둠, all 다 받아 둔 16GB PC.
// 이름을 적어 더하기: 'nobody/...' 는 안 되고 'slow/...' 는 계속 찾는 중, 그 밖에는 카드가 생긴다.
// 하는 일: made 최근에 만든 자막, done 남은 일 없음, untranslated 번역이 빠진 영상.
// long 아주 긴 이름, slow "자막 만들기"의 답이 늦다.
// 업데이트: newer 새 판이 있다(누르면 끝나지 않는다), updatefail 새 판이 있는데 깔다가 안 된다,
// mismatch 판이 달라 연결하지 못하는 다른 PC.
const flags = new Set(location.hash.slice(1).split(','));
const has = flag => flags.has(flag);
const folder = (id, path) => ({ id, path });
const movie = (name, source = false, translated = false) =>
  ({ name, dir: false, size: 1600000000, source, translated, subtitle: false, can_open: true });
const directory = name => ({ ...movie(name), dir: true, size: 0 });
const walk = n => '산책하는 날 ' + n + '화.mkv';
const sea = n => '바닷가 마을 ' + n + '화.mkv';
const films = [
  movie(walk(1), true, true), movie(walk(2), true, true),
  ...[3, 4, 5].map(n => movie(walk(n))),
  movie('夜の図書館 第一話 旅のはじまり.mp4', true), movie('夜の図書館 第二話.mp4'),
  movie(sea(7), true), movie(sea(8)), movie('여행 기록 2026-08.mp4'),
  movie('연못.mp4'), { ...movie('나들이.mp4'), subtitle: true },
];
const long = '여름 여행 둘째 날 아침부터 해 질 때까지 바닷가를 천천히 걸으며 찍은 것을 다시 저장한 영상.mp4';
const joined = '2026-08-03_바닷가마을_아침산책_원본_다시저장_마지막_정말마지막_4K_60fps_stereo_backup.mp4';
if (has('long')) {
  films.unshift(directory('여름에 다녀온 바닷가와 산책길 영상을 날짜와 장소별로 모두 모아 둔 폴더'),
    movie(long, true, true), movie(joined, true));
}
if (has('many')) {
  for (let i = 0; i < 3000; i++) films.push(movie('영상 ' + i + '.mp4'));
}
const disks = [{ name: '영상', path: '/영상' }];
const folders = [
  folder(1, '/영상/새 영상'), folder(2, '/영상/드라마'), folder(3, '/영상/다큐'), folder(4, 'H:\\'),
];
const paths = {
  '/영상': ['드라마', '다큐', '새 영상'].map(directory),
  '/영상/드라마': ['바닷가 마을', '산책하는 날', '夜の図書館'].map(directory),
};
const settings = {
  folders, language: 'ko', spoken: 'auto', listen: '', translate: '',
  remote: true, devices: [{ id: 'desk', name: '작은방 PC' }],
  engine: null, ffmpeg: null, models: null, fetching: [], instructions: null, yield_card: true,
  helpers: [],
};
const heard = ['auto', 'ja', 'en', 'zh', 'ko', 'es', 'fr', 'de'];
const model = (name, kind, title, about, size, maker, repo, files) => ({
  name, kind, title, about, size,
  detail: {
    maker, licence: name.includes('plamo') ? 'PLaMo Community License (plamo.preferredai.jp/info/plamo-community-license-en)' : 'Apache-2.0',
    page: 'https://huggingface.co/' + repo, files,
  },
  languages: name === 'listen-cohere' ? heard.filter(code => code !== 'auto') : heard,
  received: 0, state: 'missing', using: false, recommended: false, fits: true, own: false,
});
const all = [
  model('listen-cohere', 'listen', '정확한 전사', '가장 정확합니다. 영상에서 쓰는 말을 골라야 합니다. 14가지 말.',
    2266061120, 'Cohere', 'ggml-org/cohere-transcribe-2.0-GGUF',
    ['cohere-transcribe-2.0-Q8_0.gguf', 'mmproj-cohere-transcribe-2.0-Q8_0.gguf']),
  model('listen-many', 'listen', '여러 언어 전사', '일본어, 영어, 한국어 등 30가지 말을 알아듣습니다.',
    2520744608, 'Qwen', 'ggml-org/Qwen3-ASR-1.7B-GGUF',
    ['Qwen3-ASR-1.7B-Q8_0.gguf', 'mmproj-Qwen3-ASR-1.7B-Q8_0.gguf']),
  model('translate-plamo-8b', 'translate', '정확한 번역',
    '가장 잘 옮깁니다. 일이나 돈벌이에 쓰려면 만든 곳에 등록해야 합니다.', 5280445728, 'Preferred Networks',
    'pfnet/plamo-3-translate-8b-GGUF', ['plamo-3-translate-8b-Q4_K_M.gguf']),
  model('translate-plamo-2b', 'translate', '빠른 번역',
    '더 빨리 끝나고 조금 덜 정확합니다. 일이나 돈벌이에 쓰려면 만든 곳에 등록해야 합니다.', 3061859360,
    'Preferred Networks', 'mradermacher/plamo-3-translate-2b-GGUF', ['plamo-3-translate-2b.Q8_0.gguf']),
  model('translate-9b-q4', 'translate', '지시를 따르는 번역',
    '번역 지시에 적은 말투를 따르고 30가지 말을 옮깁니다. 8GB 그래픽카드부터.',
    5780090304, 'IndexTeam', 'IndexTeam/Index-Translate-9B-GGUF', ['Index-Translate-9B.Q4_K_M.gguf']),
  model('translate-9b-q8', 'translate', '지시를 따르는 번역 (큰 것)',
    '번역 지시에 적은 말투를 따르고 30가지 말을 옮깁니다. 12GB 그래픽카드부터.',
    9786060224, 'IndexTeam', 'IndexTeam/Index-Translate-9B-GGUF', ['Index-Translate-9B.Q8_0.gguf']),
];
const named = name => all.find(m => m.name === name);
const have = m => Object.assign(m, { received: m.size, state: 'ready' });
const big = has('all');
for (const name of ['listen-many', 'translate-plamo-8b']) {
  Object.assign(named(name), { using: true, recommended: true });
}
named('translate-9b-q8').fits = big;
if (big) all.forEach(have);
else if (!['missing', 'nospace', 'partial', 'failed', 'stopped', 'unfit'].some(has)) {
  all.filter(m => m.using).forEach(have);
}
// 지시를 따르는 번역만 번역 지시가 있다.
const style = () => all.some(m => m.using && m.name.startsWith('translate-9b')) ?
  '[Note] Short, natural spoken {target_language}' : null;
const models = { folder: '/모델', free: 4e10, left_seconds: null, unfit: null, all, style: style() };
if (has('unfit')) {
  models.unfit = '메모리 8GB 이상의 외장 그래픽카드가 필요합니다. 이 카드: NVIDIA GeForce GTX 1650 (4GB)';
  all.forEach(m => { m.fits = false; });
}
if (has('nospace')) models.free = 3.1e9;
if (has('partial')) {
  settings.fetching = ['listen-many', 'translate-plamo-8b'];
  have(named('listen-many'));
  Object.assign(named('translate-plamo-8b'), { received: 5.8e8, state: 'downloading' });
  models.left_seconds = 480;
}
if (has('failed')) {
  have(named('listen-many'));
  Object.assign(named('translate-plamo-8b'), { received: 2.6e9, state: { failed: '인터넷에 연결할 수 없습니다' } });
}
const batch = (id, name, left, total) => ({ id, name, left, total, can: ['pause', 'first', 'cancel'] });
const work = (name, id = 1, state = 'waiting', can = ['first', 'cancel']) => ({
  video: [1, name], batch: id, todo: ['listen', 'translate'], done: [], from: 'ja', auto: false,
  to: id === 2 ? 'en' : 'ko', state, can,
});
const works = [
  { ...work(sea(7), 1, 'working', ['pause', 'cancel']), done: ['listen'], auto: true },
  work(sea(8), 1, 'waiting', ['pause', 'cancel']),
  work(sea(9), 1, 'paused', ['resume', 'cancel']),
  work(sea(10), 1, { problem: '소리가 없는 영상입니다' }, ['retry', 'skip']),
  work(sea(11)),
  { ...work(sea(12), 1, { problem: '어느 말인지 알아내지 못했습니다' }, ['spoken', 'retry', 'skip']), from: 'auto' },
  ...[3, 4, 5].map(n => work(walk(n), 2)),
  {
    ...work(sea(6), 1, { problem: '자막은 만들었습니다. 소리가 없거나 깨져 1분은 비어 있습니다 (2분)' }, ['skip']),
    done: ['listen', 'translate'],
  },
  {
    ...work(sea(2), 1, { problem: '영상이 많이 깨져 있습니다. 148분 가운데 30분만 읽었습니다' }, ['skip']),
    done: ['listen', 'translate'],
    video: [4, '영상/드라마/바닷가 마을/' + sea(2)],
  },
];
const overview = {
  version: '0.2.0', settings, stop: null, works,
  batches: [batch(1, '바닷가 마을', 6, 12), batch(2, '새 영상', 3, 3)],
  progress: { now: [[1, sea(7)], 'translate', 0.62], loaded: 'translate', left_seconds: 240, models },
  listen_languages: heard,
  translate_languages: ['ko', 'en'],
  games: true,
};
if (has('long')) {
  works.splice(1, 0, work(long), work(joined, 1, { problem: '소리가 없는 영상입니다' }, ['retry', 'skip']));
}
if (has('untranslated')) {
  works.unshift({
    ...work(sea(1), 1, { problem: '번역하지 못한 대사가 3줄 있습니다 (12분, 35분)' }, ['skip']),
    done: ['listen', 'translate'],
  });
}
if (has('made')) {
  overview.made = [
    ...has('long') ? [[1, long], [1, joined]] : [],
    [1, walk(2)], [1, walk(1)], [4, '영상/드라마/바닷가 마을/' + sea(1)], [2, '바닷가 마을/' + sea(5)],
  ];
}
if (has('done')) {
  works.length = overview.batches.length = 0;
  overview.progress = { now: null, loaded: null, left_seconds: null, models };
}
if (has('missing') || has('nospace') || has('unfit')) {
  works.length = overview.batches.length = 0;
  overview.progress = { now: null, loaded: null, left_seconds: null, models };
}
if (['partial', 'failed', 'stopped'].some(has)) {
  for (const w of works) Object.assign(w, { state: 'waiting_model', done: [], auto: false });
  Object.assign(overview.progress, { now: null, loaded: null, left_seconds: null });
}
if (has('first')) {
  folders.length = works.length = overview.batches.length = 0;
  overview.progress = { now: null, loaded: null, left_seconds: null, models };
}
if (has('rest')) {
  Object.assign(overview.progress, { now: null, loaded: null, left_seconds: null, resting: true });
  works[0].state = 'waiting';
}
if (has('stop')) {
  overview.stop = { pc: '디스크가 연결되지 않았습니다' };
  works[0].state = 'waiting';
  overview.batches[0].can = [];
}
const desk = { id: 'desk', name: '작업실 PC', address: '192.168.0.21:45831' };
const laptop = { id: 'laptop', name: '거실 노트북', address: '192.168.0.32:45831' };
const office = { id: 'office', name: '서재 PC', address: '192.168.0.17:45831' };
const known = has('disconnected') || has('mismatch') ? [laptop, desk] : has('pcs') ? [desk, laptop] : [];
const found = [desk, office];
const helper = (pc, state, now = null) => ({ id: pc.id, name: pc.name, state, now });
overview.progress.helpers = [];
if (has('share')) {
  settings.helpers = [desk, office];
  overview.progress.helpers = [
    helper(desk, 'ready', [[1, sea(8)], 'listen', 0.35]),
    helper(office, 'ready', [[1, walk(3)], 'translate', 0.8]),
  ];
  works[1].state = works[5].state = 'working';
}
if (has('unready')) {
  settings.helpers = [desk, laptop, office];
  overview.progress.helpers = [
    helper(desk, { waiting: 4821 }), helper(laptop, 'disconnected'), helper(office, 'no_model'),
  ];
}
if (has('lend')) {
  works.length = overview.batches.length = 0;
  Object.assign(overview.progress, { now: null, left_seconds: null, helping: '작업실 PC' });
}
let revision;
const view = {
  connected: true, overview, waiting: null,
  knock: has('knock') ? ['laptop', '거실 노트북', 4821] : null,
};
let receive;
let failed = false;
const requests = [];
const send = () => receive({ payload: { revision, view: structuredClone(view) } });
window.__TAURI__ = {
  event: { listen: async (_, fn) => { receive = fn; } },
  core: {
    async invoke(command, args) {
      if (command === 'has_tray') return true;
      if (command === 'newer') return has('newer') || has('updatefail') ? '0.3.0' : null;
      if (command === 'update') {
        if (!has('updatefail')) return new Promise(() => {});
        await new Promise(done => setTimeout(done, 100));
        throw '관리자 허용을 받지 못해 업데이트하지 않았습니다';
      }
      if (command === 'known') return structuredClone(known);
      if (command === 'discover') return structuredClone(found);
      if (command === 'remove') {
        known.splice(known.findIndex(p => p.id === args.id), 1);
        return;
      }
      if (command === 'select_pc') {
        revision = args.revision;
        const pc = args.pc;
        view.waiting = pc && !known.some(p => p.id === pc.id) ? 4821 : null;
        view.connected = !view.waiting && pc?.id !== laptop.id;
        view.warning = has('mismatch') && !view.connected ?
          '두 PC의 subdarak 판이 달라 연결할 수 없습니다. 둘 다 업데이트하세요' : null;
        overview.host = pc;
        view.port = !pc && settings.remote ? 45831 : null;
        if (has('error') && !failed) {
          failed = true;
          throw 'subdarak 실행 파일을 찾지 못했습니다';
        }
        send();
        return;
      }
      if (command === 'open_page') {
        requests.push({ open_page: args });
        return;
      }
      if (command === 'reveal') {
        requests.push({ reveal: args });
        return;
      }
      const r = args.request;
      requests.push(r);
      if (r.order && has('slow')) await new Promise(done => setTimeout(done, 4000));
      if (r.add_model) {
        await new Promise(done => setTimeout(done, 300));
        if (r.add_model.startsWith('nobody/')) throw '그런 모델이 없습니다';
        if (r.add_model.startsWith('slow/')) await new Promise(() => {});
        const name = 'own-' + (all.filter(m => m.own).length + 1);
        const short = r.add_model.split('/').at(-1).replace(/-GGUF$/i, '') + '-Q4_K_M';
        const added = model(name, 'translate', short, '직접 더한 번역 AI: ' + r.add_model,
          5027783488, r.add_model.split('/')[0], r.add_model, [short + '.gguf']);
        for (const m of all) if (m.kind === 'translate') m.using = false;
        all.push(Object.assign(added, { own: true, using: true, state: 'downloading' }));
        settings.translate = name;
        settings.fetching.push(name);
        models.style = style() || '[Note] Short, natural spoken {target_language}';
        send();
        return 'done';
      }
      if (r === 'disks') return { disks };
      if (r.browse) {
        const { place, skip } = r.browse;
        const path = place.path || folders.find(f => f.id === place.folder[0]).path +
          (place.folder[1] ? '/' + place.folder[1] : '');
        const all = paths[path] || films;
        return { list: { rows: all.slice(skip, skip + 200), more: all.length > skip + 200 } };
      }
      if (r.add_folder) {
        const id = (folders.at(-1)?.id || 0) + 1;
        folders.push(folder(id, r.add_folder.path));
        send();
        return { folder: id };
      }
      if (r.set) {
        Object.assign(settings, r.set);
        for (const kind of ['listen', 'translate']) {
          if (!r.set[kind]) continue;
          for (const m of all) if (m.kind === kind) m.using = m.name === r.set[kind];
          models.style = style();
        }
        if (r.set.helpers) overview.progress.helpers = r.set.helpers.map(pc => helper(pc, 'ready'));
      }
      const receive = names => {
        for (const name of names) {
          if (settings.fetching.includes(name)) continue;
          settings.fetching.push(name);
          named(name).state = 'downloading';
        }
      };
      if (r.download) receive(r.download);
      if (r.order) {
        const needed = all.filter(m => m.using && r.order.todo.includes(m.kind) && m.state !== 'ready');
        receive(needed.map(m => m.name));
      }
      if (r.allow) settings.devices.push({ id: r.allow.device, name: view.knock[1] });
      if (r === 'stop_download') {
        for (const name of settings.fetching) {
          if (named(name).state !== 'ready') Object.assign(named(name), { received: 0, state: 'missing' });
        }
        settings.fetching = [];
      }
      if (r.drop_model) {
        if (named(r.drop_model).own) all.splice(all.indexOf(named(r.drop_model)), 1);
        else Object.assign(named(r.drop_model), { received: 0, state: 'missing' });
      }
      if (r.move_folder) Object.assign(folders.find(f => f.id === r.move_folder.id), r.move_folder);
      if (r.remove_folder) settings.folders = folders.filter(f => f.id !== r.remove_folder.id);
      if (r.skip) works.splice(works.findIndex(w => String(w.video) === String(r.skip)), 1);
      if (r.forget) settings.devices = settings.devices.filter(d => d.id !== r.forget.device);
      if (r.resume === 'all') {
        overview.stop = null;
        overview.progress.resting = false;
      }
      if (r.pause === 'all') overview.stop = 'user';
      send();
      return 'done';
    },
  },
};

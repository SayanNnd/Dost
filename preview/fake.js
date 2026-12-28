// Imitates the engine, Tauri and Chrome for one page. It runs before the scripts of the page.
// Add a scene here to see a new state: each entry is [milliseconds to wait, event, payload].
(() => {
  const REQUEST = 'Asha ko mail karo ki kal 5 baje milte hain';
  const QUESTION = 'मैं Gmail में "सेंड" बटन पर क्लिक करने वाली हूँ। क्या मैं आगे बढ़ सकती हूँ?\nTo: asha@example.com\nSubject: Bijli ka bill\nMessage body: Rakam Rs 2,365 hai. Last date 14 January 2027 hai.';
  const TASKS = [
    { id: 'a', at: Date.now() + 86400000, repeat: 'none', task: 'Pay the electricity bill' },
    { id: 'b', at: Date.now() + 172800000, repeat: 'daily', task: 'दवाई लेने की याद दिलाओ' },
  ];
  const WAITING = [
    { id: 1, task: 'Calculator kholo', held: false, begun: false },
    { id: 2, task: 'Draft a mail to Ravi with the bill amount', held: false, begun: true },
    { id: 3, task: 'कैलेंडर खोलो', held: false, begun: false },
  ];
  /** Sound with the rhythm of speech: words, loud and soft, and a pause. */
  const babble = () => Int16Array.from({ length: 24000 * 4 }, (_, i) => {
    const t = i / 24000;
    const word = Math.max(0, Math.sin(t * 13)) * (0.35 + 0.65 * Math.abs(Math.sin(t * 2.1))) * (t % 1.7 < 1.35 ? 1 : 0);
    return Math.sin(2 * Math.PI * 190 * t) * word * 7000;
  });
  const step = (name, args, state = 'running', text = '') => ({ name, args, state, text });
  const asking = [[0, 'buttons', ['Yes, do it', 'No']], [0, 'ask', QUESTION], [0, 'state', 'asking']];
  const SCENES = {
    ready: [],
    listening: [[0, 'listening', true], [300, 'live', 'Asha ko mail karo ki kal']],
    'long words': [[0, 'listening', true], [300, 'live', 'Asha ko mail karo ki kal shaam ko paanch baje library ke saamne milte hain aur project ki report bhi saath mein le aana, warna sir bahut gussa ho jayenge']],
    one: [[0, 'listening', true], [300, 'live', 'Gaana chalao']],
    working: [[0, 'user', REQUEST], [0, 'state', 'thinking'], [0, 'step', step('type', { text: 'Kal 5 baje milte hain' })]],
    question: [[0, 'user', REQUEST], [0, 'state', 'thinking'], ...asking],
    command: [[0, 'user', 'Dost, mera project build karo'], [0, 'state', 'thinking'], [0, 'step', step('run_command', { command: 'npm run build' })], [0, 'buttons', ['Yes, do it', 'No']],
      [0, 'ask', 'मैं PowerShell में यह चलाने वाला हूँ। चलाऊँ?\nC:\\Users\\Asha\\shop> npm run build'], [0, 'state', 'asking']],
    private: [[0, 'state', 'thinking'], [0, 'secret', 'Password in Example Bank']],
    paused: [[0, 'paused', 'You are using the mouse'], [0, 'state', 'paused']],
    speaking: [[0, 'user', REQUEST], [0, 'dost', 'मेल भेज दिया।'], [0, 'state', 'speaking'], [0, 'voice', { id: 1, block: babble() }]],
    reply: [[0, 'user', REQUEST], [0, 'dost', 'मेल भेज दिया। आशा को कल 5 बजे का समय मिल गया है।'], [0, 'state', 'idle']],
    'long reply': [[0, 'user', 'Is page ka summary do'], [0, 'dost', Array(12).fill('यह एक लंबा जवाब है, ताकि आप देख सकें कि पन्ना कैसे चलता है। It mixes scripts too.').join(' ')]],
    error: [[0, 'error', 'Sarvam did not accept the API key. Check it in the settings.']],
    'saved tasks': [[0, 'later', TASKS]],
    'after this': [[0, 'user', REQUEST], [0, 'state', 'thinking'], [0, 'step', step('type', { text: 'Kal 5 baje milte hain' })], [0, 'list', WAITING]],
    'after a stop': [[0, 'list', WAITING.map((t) => ({ ...t, held: true }))], [0, 'state', 'idle']],
    'whole task': [
      [300, 'listening', true], [500, 'live', 'Asha ko mail'], [500, 'live', REQUEST], [600, 'listening', false], [0, 'live', ''],
      [0, 'user', REQUEST], [0, 'state', 'thinking'], [900, 'step', step('scroll', { direction: 'down' })],
      [900, 'step', step('type', { text: 'Kal 5 baje milte hain' })], [900, 'step', step('type', { text: 'Kal 5 baje milte hain' }, 'done')], [400, ...asking[0].slice(1)], ...asking.slice(1),
    ],
  };
  const DONE = [[0, 'ask', null], [0, 'state', 'thinking'], [600, 'step', step('click', {})], [600, 'step', step('click', {}, 'done', 'Clicked "Send"')],
    [500, 'state', 'speaking'], [0, 'dost', 'हो गया।'], [1200, 'state', 'idle']];
  const STOPPED = [[0, 'ask', null], [0, 'state', 'idle'], [0, 'dost', 'ठीक है, मैंने नहीं किया।']];

  const desktop = location.pathname.startsWith('/ui/');
  const defaults = {
    userName: '', language: 'auto', voice: 'simran_enhi_customer', mascot: 'bulbul', sounds: {},
    custom: { name: 'Mera Dost', bird: 'neeli', head: '#e0457b', wing: '#2a9d8f', chest: '#ffe08a', beak: '#ff7a1a', manner: '' }, profanity: false, funny: false,
    size: 'medium', tasks: true, speechInput: true, spokenReplies: true, pictures: true, translation: true,
    riskCheck: true, startWithComputer: true, holdToTalk: false, dictation: true, chatModel: 'sarvam-105b', reasoning: 'low', replyReader: 'sarvam-1-lora-v2', planning: true, memory: true, fillPrivate: false, useTerminals: true, trustRequests: true, runCommands: true, screens: true, backgroundLookup: true, mcpGate: 'read', freefall: true, backgroundJobs: true, jobWorker: 'dost', jobLimit: 10,
  };

  // ---------------------------------------------------------------- the engine

  let emit = () => {};
  let askSecret = async () => {};
  let running = 0;
  let listening = false;
  let tasks = [];
  let line = [];

  async function play(events) {
    const mine = ++running;
    for (const [wait, type, payload] of events) {
      if (wait) await new Promise((done) => { setTimeout(done, wait); });
      if (mine !== running) return;
      if (type === 'listening') listening = payload;
      if (type === 'later') tasks = payload;
      if (type === 'list') line = payload;
      // The extension asks for a private value itself, so there the engine only asks its hands.
      if (type === 'secret' && !desktop) askSecret();
      else emit(type, payload);
    }
  }

  function start(show, secret) {
    emit = show;
    askSecret = secret ?? askSecret;
    play(SCENES[new URLSearchParams(location.search).get('scene')] ?? []);
  }

  function answer(name, value) {
    if (name !== 'audio' && !['size', 'glow'].includes(name)) console.info('Page to app:', name, name === 'secret' ? '(private)' : value ?? '');
    const on = {
      talk: () => play(document.body.dataset.state !== 'idle' ? STOPPED.slice(0, 2) : [[0, 'listening', !listening], [0, 'live', '']]),
      quiet: () => play([[0, 'listening', false]]),
      submit: () => play([[0, 'user', value], [0, 'state', 'thinking'], [700, 'step', step('scroll', { direction: 'down' })], [700, 'state', 'idle'], [0, 'dost', `Preview: you typed "${value}".`]]),
      press: () => play(value === 'yes' ? DONE : STOPPED),
      secret: () => play([[0, 'secret', null], ...(value === null ? STOPPED : DONE)]),
      'mic-failed': () => play([[0, 'listening', false], [0, 'error', value]]),
      'change-list': () => {
        const first = line.find((t) => t.id === (value.next ?? value.now));
        const rest = line.filter((t) => t !== first && t.id !== value.remove).map((t) => ({ ...t, held: false }));
        play([[0, 'list', first && value.next ? [first, ...rest] : rest], ...(value.now ? [[0, 'user', first.task], [0, 'state', 'thinking']] : [])]);
      },
      'remove-later': () => play([[0, 'later', tasks.filter((t) => t.id !== value)]]),
      size: () => { if (window.frameElement) window.frameElement.style.height = `${value[1]}px`; },
      'open-settings': () => parent.location.assign('/#app/settings'),
    };
    on[name]?.();
  }

  const tables = () => fetch('/preview/tables.json').then((r) => r.json());
  /** One second of a soft note, in place of the voice of Bulbul. */
  const tone = () => Int16Array.from({ length: 24000 }, (_, i) => Math.sin((2 * Math.PI * 440 * i) / 24000) * Math.sin((Math.PI * i) / 24000) * 8000);
  /** The real choice of a voice is in Rust: crates/core/src/mascots.rs. */
  const voice = ({ language, sounds, mascot }) => (language === 'ur-IN'
    ? { speaks: false, note: 'Sarvam has no voice for this language yet. Dost answers in text.' }
    : { speaks: true, name: sounds[mascot]?.speaker.split('_')[0] || 'Preview', note: '' });
  let memories = [
    { id: 'a', kind: 'preference', text: 'Use the Brave browser', scope: '', source: 'hamesha Brave use karo', at: 0, fails: 0 },
    { id: 'b', kind: 'correction', text: 'Use the work account', scope: 'mail to the office', source: 'nahi, office wale account se', at: 0, fails: 0 },
    { id: 'c', kind: 'workflow', text: 'open_app Spotify; click "Search"; type the text and press Enter; click "Play"', scope: 'Gaana chalao', source: '', at: 0, fails: 2 },
  ];
  const memory = (change) => {
    if (change?.clear) memories = [];
    if (change?.remove) memories = memories.filter((m) => m.id !== change.remove);
    if (change?.edit) memories = memories.map((m) => (m.id === change.edit ? { ...m, text: change.text, fails: 0 } : m));
    return memories;
  };
  let github = null;
  let linkedin = null;
  const connections = async (change) => {
    if (change?.linkedin) linkedin = 'Asha Rao';
    if (change?.linkedinOff) linkedin = null;
    if (change?.disconnect) github = null;
    if (change?.repo) {
      if (!/^[\w.-]+\/[\w.-]+$/.test(change.repo)) throw 'Write the repository as owner/name, for example asha/shop.';
      github = { repo: change.repo, account: 'asha' };
    }
    const at = Date.now();
    const requests = github ? [
      { at, server: 'GitHub', tool: 'issue_read', what: 'issue_number 30, method get_comments, owner asha, page 9, perPage 5, repo shop', problem: '' },
      { at: at - 400, server: 'GitHub', tool: 'issue_read', what: 'issue_number 31, method get, owner asha, repo shop', problem: 'GitHub answered with an error.' },
    ] : [];
    return { github, linkedin, requests };
  };
  window.preview = { start, answer, tables, tone, voice, memory, defaults };

  // ---------------------------------------------------------------- Tauri and Chrome

  const KEY = desktop ? 'preview-desktop' : 'preview-extension';
  const saved = () => JSON.parse(localStorage.getItem(KEY) ?? '{}');
  // The preview needs no key, so it does not keep one that somebody types.
  const save = ({ apiKey, ...change }) => localStorage.setItem(KEY, JSON.stringify({ ...saved(), ...change, ...(apiKey && { hasKey: true }) }));

  let stopped = false;
  let turn = -1; // Which paper comes next.
  let bills = 0; // The same for two bills next to each other.
  const MEETING = {
    transcript: {
      names: {},
      entries: [
        [0, 5, 1, 'नमस्ते, चलो शुरू करते हैं। Demo का video किसके पास है?'], [6, 11, 2, 'Yes, I will record the demo video by tomorrow evening.'], [12, 15, 1, 'Budget पाँच हज़ार रखते हैं।'],
        [16, 19, 3, 'Actually hosting के लिए ज़्यादा लगेगा। ₹8,000 कर दें?'], [20, 24, 1, 'हाँ, ₹8,000 ठीक है। Final.'], [25, 30, 2, 'Somebody should check the bill reminder on the phone.'],
        [31, 36, 1, 'Asha से बोलो Friday तक poster बना दे।'], [37, 40, 3, 'क्या हम logo भी बदलें?'], [41, 44, 1, 'बाद में देखते हैं।'],
      ].map(([from, to, speaker, text]) => ({ from, to, speaker, text })),
    },
    notes: {
      title: 'Demo and release', summary: 'They planned the demo video and the budget for hosting. Speaker 2 records the video.',
      decisions: [{ text: 'Budget ₹8,000 final', who: '', due: '', lines: [5], check: false }],
      actions: [{ text: 'Record the demo video', who: 'Speaker 2', due: 'tomorrow evening', lines: [2], check: false }, { text: 'Make the poster', who: 'Asha', due: 'Friday', lines: [7], check: false }, { text: 'Check the bill reminder on the phone', who: '', due: '', lines: [6], check: false }],
      open: [{ text: 'Logo भी बदलें?', who: '', due: '', lines: [8, 9], check: false }],
    },
  };
  const meeting = {
    now: {},
    write() {
      meeting.tell({ state: 'writing' });
      meeting.wait = setTimeout(() => meeting.tell({ state: 'ready', seconds: 44, transcript: structuredClone(MEETING.transcript) }), 1200);
    },
  };
  // `?post=unsure`, `?post=failed` and `?post=done` show what LinkedIn can answer.
  const draft = {
    now: { stage: 'draft', text: '', audience: 'everyone', media: null, account: { id: 'a1', name: 'Asha Rao' }, links: [], most: 3000, canUndo: false, problem: '', link: '', past: [] },
    old: [],
    text(text) {
      if (draft.now.text) draft.old.push(draft.now.text);
      draft.tell({ stage: 'draft', text, problem: '', links: text.match(/https?:\/\/\S+/g) ?? [], canUndo: draft.old.length > 0 });
    },
    async act(value) {
      const how = new URLSearchParams(location.search).get('post');
      const wait = (ms) => new Promise((done) => { setTimeout(done, ms); });
      const { stage, text, account, audience, media } = draft.now;
      if (value.do === 'write') {
        await wait(700);
        draft.text(text ? `${text.split('\n\n')[0]}\n\n#Sarvam` : 'Aaj humne Dost ka pehla demo diya.\n\nDost ek voice agent hai: aap bolte ho, woh aapke computer par kaam karta hai. 4 log, 5 din.\n\nDemo yahan hai: https://dost.example/demo\n\n#Sarvam');
        return text ? [] : ['4', '5'];
      }
      if (value.do === 'type') draft.tell({ stage: 'draft', text: value.text, links: value.text.match(/https?:\/\/\S+/g) ?? [], problem: '' });
      if (value.do === 'take') draft.text(value.text);
      if (value.do === 'audience') draft.tell({ audience: value.audience });
      if (value.do === 'undo') { const old = draft.old.pop(); draft.tell({ text: old, canUndo: draft.old.length > 0 }); }
      if (value.do === 'detach') draft.tell({ media: null });
      if (value.do === 'clear') { draft.old = []; draft.tell({ stage: 'draft', text: '', media: null, canUndo: false, problem: '' }); }
      if (value.do === 'look') return { account, audience, text: text.trim(), media };
      const done = (link) => draft.tell({ stage: 'posted', text: '', media: null, link, canUndo: false, problem: '', past: [{ at: Date.now(), account: account.name, text, link }, ...draft.now.past] });
      if (value.do === 'found') value.there ? done('') : draft.tell({ stage: 'draft', problem: '' });
      if (value.do === 'stop') draft.tell({ stage: 'failed', problem: 'You stopped it. Nothing was posted.' });
      if (value.do === 'post') {
        draft.tell({ stage: 'sending', problem: '' });
        await wait(900);
        if (draft.now.stage !== 'sending') return;
        draft.tell({ stage: 'sent' });
        await wait(700);
        if (how === 'unsure') draft.tell({ stage: 'unsure', problem: 'LinkedIn did not answer after Dost sent the post. Nobody knows if the post is on LinkedIn. Look at your profile before you post it again.' });
        else if (how === 'failed') draft.tell({ stage: 'failed', problem: 'LinkedIn takes no more requests from this account now. Try again later. Nothing was posted.' });
        else done('https://www.linkedin.com/feed/update/urn:li:share:7000/');
      }
      void stage;
    },
  };
  // `?job=failed` shows a job without its PDF, and `?job=slow` one that takes long.
  const work = {
    all: [],
    show() { work.tell?.([...work.all].reverse()); },
    async run(job) {
      const how = new URLSearchParams(location.search).get('job');
      const steps = ['Thinking about it', 'Searching: laptop under 80000 India', 'Reading croma.com', 'Reading reliancedigital.in', 'Reading flipkart.com', 'Writing the report', 'Making the PDF'];
      Object.assign(job, { stage: 'working', began: Date.now(), ended: 0, problem: '', spent: 0 });
      for (const step of steps) {
        if (job.stage !== 'working') return;
        Object.assign(job, { step, spent: job.spent + 0.09 });
        work.show();
        await new Promise((done) => { setTimeout(done, how === 'slow' ? 60000 : 900); });
      }
      if (job.stage !== 'working') return;
      Object.assign(job, { ended: Date.now(), step: '', written: true, title: 'Three laptops under ₹80,000' });
      if (how === 'failed' && !job.tried) Object.assign(job, { stage: 'failed', tried: true, problem: 'The report is written, but its PDF did not come out: The PDF did not come out whole. Try the PDF again.' });
      else Object.assign(job, { stage: 'done', file: 'Three laptops under ₹80,000.pdf', unproven: 1 });
      work.show();
      work.next();
    },
    next() {
      const job = work.all.find((j) => j.stage === 'waiting');
      if (job && !work.all.some((j) => j.stage === 'working')) work.run(job);
    },
    act(value) {
      const job = work.all.find((j) => j.id === value.id);
      if (value.do === 'start') {
        if (!value.request.trim()) throw 'Say what Dost should find out.';
        const id = `job-${Date.now()}`;
        work.all.push({ id, request: value.request, facts: value.facts, title: value.request, stage: 'waiting', step: '', spent: 0, most: 10, unproven: 0 });
        work.next();
        work.show();
        return id;
      }
      if (value.do === 'cancel') Object.assign(job, { stage: 'stopped', ended: Date.now() });
      if (value.do === 'again') Object.assign(job, { stage: 'waiting', step: '' });
      if (value.do === 'remove') work.all = work.all.filter((j) => j !== job);
      work.next();
      work.show();
    },
  };
  // The other devices. `?linked` begins with a phone, and `?linked=late` without a way to the server.
  const linked = new URLSearchParams(location.search).get('linked');
  const link = {
    me: linked === null ? null : { id: 'pc', name: 'Asha laptop' },
    others: linked === null ? [] : [{ id: 'phone', name: 'Asha phone' }],
    chats: linked === null ? [] : [{ id: 'from-phone', gone: false, body: { title: 'Jaipur trip', dropped: [], lines: [
      { id: 'a', at: Date.now() - 900_000, role: 'user', content: 'Yeh hotel kaisa hai?', left: 'picture' },
      { id: 'b', at: Date.now() - 890_000, role: 'assistant', content: 'Hotel **Pearl Palace** accha hai: Hawa Mahal se 15 minute, aur ₹2,400 ek raat.' }] } }],
    now: () => {
      const chats = link.chats.splice(0);
      const late = linked === 'late';
      return {
        state: { server: 'https://sync.dost.example', me: link.me, others: link.others, at: Date.now(), waiting: late ? 2 : 0, name: 'ASHA-LAPTOP', problem: late ? 'The server for your devices does not answer. Your changes are safe here and go out later.' : '' },
        tasks: link.others.length ? [
          { device: 'Asha phone', text: 'Asha ko mail karo ki kal 5 baje milte hain', state: 'asks', over: false, at: Date.now() - 120_000 },
          { device: 'Asha phone', text: 'Bijli ka bill dekho aur draft banao', state: 'waits', over: false, at: Date.now() - 240_000 },
          { device: 'Asha phone', text: 'Kal ka alarm lagao', state: 'ended', over: true, at: Date.now() - 5_400_000 }] : [],
        chats,
      };
    },
    async act(value) {
      await new Promise((done) => { setTimeout(done, 300); });
      if (value.do === 'code') return '7K3M-0QXV-P4ZT-91HB';
      if (value.do === 'begin' || value.do === 'join') Object.assign(link, { me: { id: 'pc', name: value.name }, others: value.do === 'join' ? [{ id: 'phone', name: 'Asha phone' }] : [] });
      if (value.do === 'leave') Object.assign(link, { me: null, others: [] });
      if (value.do === 'unlink') link.others = [];
      if (value.do !== 'chats') link.tell?.();
    },
  };
  /** Numbers that look real, for the dashboard. `?usage=none` shows the first day. */
  function usage() {
    if (new URLSearchParams(location.search).get('usage') === 'none') return {};
    return Object.fromEntries(Array.from({ length: 24 }, (_, i) => {
      const n = i % 6 === 4 ? 0 : 0.25 + 0.75 * Math.abs(Math.sin(i * 1.9 + 1));
      const count = (o) => ({ requests: 0, input: 0, cached: 0, output: 0, letters: 0, ms: 0, rupees: 0, ...o });
      const all = {
        chat: count({ requests: Math.round(60 * n), input: Math.round(210000 * n), output: Math.round(9000 * n), rupees: 2.3 * n }),
        gemma: count({ requests: Math.round(9 * n), input: Math.round(12000 * n), output: Math.round(2500 * n), rupees: 0.64 * n }),
        prism: count({ requests: Math.round(14 * n), input: Math.round(6000 * n), rupees: 0.02 * n }),
        saaras: count({ requests: Math.round(11 * n), ms: Math.round(240000 * n), rupees: 1.96 * n }),
        bulbul: count({ requests: Math.round(16 * n), letters: Math.round(1300 * n), rupees: 2.6 * n }),
      };
      const date = new Date(Date.now() - i * 86400000).toISOString().slice(0, 10);
      return [date, { models: n ? all : {}, asked: Math.round(12 * n), words: Math.round(130 * n), steps: Math.round(41 * n) }];
    }));
  }

  /** The voice of a family member. */
  const relative = { there: false, on: false, otherKey: false, leaving: 0 };

  if (desktop) {
    const calls = {
      connect: ({ channel }) => {
        const { mascot, custom } = { ...defaults, ...saved() };
        channel.onmessage({ type: 'mascot', payload: { id: new URLSearchParams(location.search).get('bird') ?? mascot, custom, family: new URLSearchParams(location.search).has('family') } });
        start((type, payload) => channel.onmessage({ type, payload }));
      },
      settings: async () => ({ ...defaults, hasKey: false, hotkey: 'Control+Shift+Space', system: 'windows', ...saved(), ...(await tables()) }),
      save_settings: ({ value }) => save(value),
      memory: ({ value }) => memory(value),
      connections: ({ value }) => connections(value),
      reply_reader: async () => ({ runs: false, riskCheck: true, file: 'C:\\Users\\you\\AppData\\Roaming\\Dost\\reply-reader.gguf' }),
      report: async () => 'Dost, in the preview\n12:00:00 a request',
      voice: ({ value }) => voice(value),
      sample: () => tone().buffer,
      // The real sentence and its three new words are in crates/core/src/sarvam/voices.rs. Here every recording is good.
      family: async ({ value }) => {
        if (value.do === 'ask') return { sentence: value.language === 'hi-IN' ? 'यह मेरी अपनी आवाज़ है। दोस्त इस कंप्यूटर पर मेरी आवाज़ में बोल सकता है, यह मेरी इजाज़त है। यह इजाज़त कभी भी वापस ली जा सकती है। आज के मेरे तीन शब्द हैं: आम, नदी, चाँद।' : 'This is my own voice. Dost may speak in my voice on this computer, and I give my permission for that. I can take it back at any time. My three words for today are: mango, river, moon.' };
        if (value.do === 'away') {
          await new Promise((done) => { setTimeout(done, 900); });
          // "?kept" in the address: Sarvam does not answer.
          Object.assign(relative, { there: false, on: false, leaving: relative.leaving + new URLSearchParams(location.search).has('kept') });
        }
        if (value.do) relative.on = value.do === 'on';
        return { ...relative };
      },
      family_sound: async (sound) => {
        await new Promise((done) => { setTimeout(done, 1500); });
        if (sound.length < 5 * 32000) throw 'The recording is too short. Read the whole sentence, slowly.';
        return { ...Object.assign(relative, { there: true, on: false }) };
      },
      home: () => ({ today: new Date().toISOString().slice(0, 10), days: usage(), tasks: TASKS, waiting: line, pricesFrom: '25 December 2026' }),
      chat: async ({ value, channel }) => {
        const sees = value.some((line) => line.image);
        const words = new URLSearchParams(location.search).get('answer') ?? (sees ? 'Yeh bijli ka bill **₹1,240** ka hai. Last date **5 January 2027** hai.' : null) ?? 'Try **khichdi**. It takes 25 minutes and one cooker:\n\n1. Wash 1 cup rice and half a cup moong dal.\n2. Fry jeera, haldi and *hing* in ghee.\n3. Add 4 cups water and `salt`, then three whistles.\n\nEat it with dahi and papad. Aur kuch hai ghar mein?';
        for (const word of words.match(/\S+\s*/g)) {
          await new Promise((done) => { setTimeout(done, 25); });
          if (stopped) break;
          channel.onmessage(word);
        }
        stopped = false;
      },
      meeting_watch: ({ channel }) => { meeting.tell = (state) => channel.onmessage(meeting.now = { ...meeting.now, problem: '', ...state }); meeting.tell({ state: 'idle' }); },
      meeting: async ({ value }) => {
        const at = Date.now();
        if (value.do === 'start') { meeting.tell({ state: 'opening', id: `m-${at}`, at }); setTimeout(() => meeting.tell({ state: 'recording', at: Date.now() }), 600); }
        if (value.do === 'stop') meeting.write();
        if (value.do === 'delete' || value.do === 'taken') { clearTimeout(meeting.wait); meeting.tell({ state: 'idle', id: '', transcript: null }); }
        if (value.do === 'again') meeting.write();
      },
      meeting_file: async () => { meeting.tell({ state: 'writing', id: `m-${Date.now()}`, at: Date.now() }); meeting.write(); },
      meeting_notes: async () => { await new Promise((done) => { setTimeout(done, 900); }); return MEETING.notes; },
      job_watch: ({ channel }) => { work.tell = (state) => channel.onmessage(state); work.show(); },
      job: async ({ value }) => work.act(value),
      sync_watch: ({ channel }) => { link.tell = () => channel.onmessage(link.now()); link.tell(); },
      sync: async ({ value }) => link.act(value),
      post_watch: ({ channel }) => { draft.tell = (state) => channel.onmessage(draft.now = { ...draft.now, ...state }); draft.tell({}); },
      post: ({ value }) => draft.act(value),
      post_file: async (bytes, name) => { draft.file = bytes; draft.tell({ media: { id: `file-${Date.now()}`, name, kind: name.endsWith('.mp4') ? 'video' : 'picture', size: bytes.length, mark: '' } }); },
      post_media: async () => draft.file,
      chat_stop: () => { stopped = true; },
      do_task: () => {},
      // One paper after the other: a bill with a blurred date, a card, a letter and a box of medicine.
      read_bill: () => {
        const [sure, none] = [(value) => ({ value, sure: true }), { value: '', sure: false }];
        const all = { issuer: none, amount: none, amountAfter: none, dueDate: none, date: null, time: none, subject: none, point: none, medicine: none, expiry: none, partial: false };
        const papers = [
          { form: true, words: 'This bill is from Bijli Board. You have to pay ₹1,550.00. I am not sure of the last date. Please check it.', paper: { ...all, kind: 'bill', issuer: sure('Bijli Board'), amount: sure('₹1,550.00'), amountAfter: sure('₹1,595.00') } },
          { form: true, words: 'This paper is from Shanti Eye Hospital. The visit is on 14 January 2027. The time is 10:30 AM.', paper: { ...all, kind: 'visit', issuer: sure('Shanti Eye Hospital'), dueDate: sure('14/01/2027'), date: '2027-01-14', time: sure('10:30 AM') } },
          { form: true, words: 'This letter is from Nagar Palika. The day in it is 3 January 2027. Ward 7 mein subah 9 se shaam 5 baje tak paani nahi aayega.', paper: { ...all, kind: 'letter', issuer: sure('Nagar Palika'), subject: sure('Paani band rahega'), dueDate: sure('03/01/2027'), date: '2027-01-03' } },
          { form: false, words: 'The name of this medicine is CALCIVIT-D3 Tablets. The expiry date on it is 02/2027. I do not say how to take it. Please ask your doctor or your chemist.', paper: { ...all, kind: 'medicine', medicine: sure('CALCIVIT-D3 Tablets'), expiry: sure('02/2027') } },
        ];
        return papers[(turn += 1) % papers.length];
      },
      bill_values: () => {
        const [sure, none] = [(value) => ({ value, sure: true }), { value: '', sure: false }];
        const all = { kind: 'bill', issuer: sure('Bijli Board'), dueDate: sure('05/01/2027'), date: '2027-01-05', partial: false };
        return (bills += 1) % 2 ? { ...all, amount: sure('₹1,550.00'), period: sure('Dec 2026'), month: '2026-12' } : { ...all, amount: { value: '₹1,240.00', sure: false }, period: none, month: null };
      },
      compare_bills: ({ value: { bills, anyway } }) => {
        const none = bills.findIndex((bill) => !bill.month);
        if (none >= 0) return { question: `Which month is the ${['first', 'second'][none]} bill for? Choose the month.`, mayGoOn: false, draft: '' };
        if (!anyway && bills[1].month !== '2026-11') return { question: 'The bill for November 2026 is missing. Choose it, or compare these two bills as they are.', mayGoOn: true, draft: '' };
        return { question: '', mayGoOn: false, draft: 'Bijli Board: The bill for December 2026 is ₹1,550. For November 2026 it was ₹1,240. That is ₹310 more (25%). The last date to pay is 5 January 2027.' };
      },
      read_recording: async () => {
        await new Promise((done) => setTimeout(done, 1500));
        return {
          text: 'Doctor sahab ne bola ki BP ki dawai subah ek baar leni hai. Agli visit 16 January ko 10:30 baje. Fees ₹750 thi. Send it to Asha.', finished: true,
          heard: 'Um, doctor sahab ne bola ki BP ki dawai subah ek baar leni hai. Agli visit 14 January ko hai, nahi nahi, 16 January ko das tees baje. Fees 750 rupaye thi. Send it to Asha.',
          check: [{ words: 'Asha', heard: true }, { words: '16 January ko 10:30 baje', heard: false }, { words: '₹750', heard: true }], leftOut: ['14'],
        };
      },
      save_reminder: () => ({ at: Date.now() + 86400000 }),
    };
    const button = (name) => async () => console.info('Window:', name);
    window.__TAURI__ = {
      window: { getCurrentWindow: () => ({ minimize: button('minimize'), toggleMaximize: button('maximize'), close: button('close') }) },
      core: {
        Channel: class {},
        invoke: async (name, args, options) => (calls[name] ? calls[name](args, decodeURIComponent(options?.headers?.['x-name'] ?? '')) : answer(name.replaceAll('_', '-'), args?.value)),
      },
    };
  } else {
    window.chrome = Object.assign(window.chrome ?? {}, {
      storage: {
        local: { get: async () => ({ mascot: defaults.mascot, ...saved(), apiKey: 'preview', linked: linked !== null }), set: async (change) => save(change) },
        onChanged: { addListener: (call) => addEventListener('storage', ({ key }) => { if (key === KEY) call({ settings: {} }); }) },
      },
      runtime: {
        openOptionsPage: () => parent.location.assign('/#setup'),
        onMessage: { addListener() {} },
        // The service worker answers here, and the only messages are for the other devices.
        sendMessage: async (message) => {
          const code = await link.act(message);
          const { state, tasks } = link.now();
          return { value: { state: { ...state, name: 'Chrome' }, tasks, code } };
        },
      },
      scripting: {
        executeScript: async ({ args }) => {
          if (args?.[0] === 'fillSecret') play(DONE);
          return [{ result: args?.[0] === 'secret' ? { name: 'Password', origin: 'https://bank.example', title: 'Example Bank' } : { ok: true, text: '' } }];
        },
      },
    });
  }

  new EventSource('/changes').onmessage = () => location.reload();
})();

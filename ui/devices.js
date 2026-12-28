// The devices of the user: the link between them in the settings, and what the others do. The app and the extension use it.
const $ = (id) => document.getElementById(id);
const make = (tag, props = {}, ...inside) => {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...inside);
  return el;
};
const STATES = { waits: 'waits', working: 'works on it', asks: 'waits for your answer there', paused: 'paused', ended: 'ended', stopped: 'stopped', ready: 'the PDF is ready there', failed: 'did not work' };
const plain = (error) => error?.message ?? String(error);
const ago = (at) => {
  if (!at) return '';
  const minutes = Math.floor((Date.now() - at) / 60000);
  if (minutes < 1) return 'now';
  return minutes < 60 ? `${minutes} min ago` : `${Math.floor(minutes / 60)} h ago`;
};

/** The list of what the other devices do. Gives a function that shows new tasks. */
export function elsewhere(box) {
  let tasks = [];
  function draw() {
    box.hidden = !tasks.length;
    box.querySelector('ul').replaceChildren(...tasks.slice(0, 6).map((task) => {
      const line = make('li', {}, make('time', { textContent: task.device }), make('span', { textContent: task.text }), make('small', { textContent: `${[STATES[task.state] ?? task.state, ago(task.at)].filter(Boolean).join(', ')}` }));
      line.dataset.state = task.state;
      return line;
    }));
  }
  setInterval(draw, 60_000);
  return (now) => { tasks = now; draw(); };
}

/** `ask(what)` presses a button, and `follow(handler)` gives the state at once and after each change. `heard(news)` gets the rest of it, and `things` says what the devices share. */
export function devices({ ask, follow, heard, things = 'chats and reminders' }) {
  const form = $('link-form');
  const { name, server, code } = form.elements;
  let sure = null;

  const say = (text = '') => { $('devices-note').textContent = text; };
  const act = async (button, wait, what, done = '') => {
    button.disabled = true;
    say(wait);
    let answer;
    try {
      answer = await ask(what);
      say(done);
    } catch (error) {
      say(plain(error));
    }
    button.disabled = false;
    return answer;
  };

  const first = () => { form.querySelector('button').textContent = code.value.trim() ? 'Link this device' : 'Begin with this device'; };
  code.oninput = first;
  form.onsubmit = async (event) => {
    event.preventDefault();
    const joins = Boolean(code.value.trim());
    const what = { do: joins ? 'join' : 'begin', server: server.value, code: code.value, name: name.value };
    await act(form.querySelector('button'), 'Asking the server…', what, joins ? `Linked. Your ${things} come now.` : 'Ready. Make a code for your other device.');
    if (!$('linked').hidden) { code.value = ''; first(); }
  };
  $('device-code').onclick = async (event) => {
    const text = await act(event.target, '', { do: 'code' });
    $('code').hidden = !text;
    if (!text) return;
    $('code').querySelector('strong').textContent = text;
    clearTimeout($('code').timer);
    $('code').timer = setTimeout(() => { $('code').hidden = true; }, 600_000);
  };
  /** A link ends with the second click. */
  function twice(button, question, work) {
    button.onclick = () => {
      if (sure !== button) {
        const old = button.textContent;
        sure = button;
        say(question);
        button.textContent = 'Yes, unlink it';
        setTimeout(() => { if (sure === button) sure = null; button.textContent = old; }, 6000);
        return;
      }
      sure = null;
      work(button);
    };
  }
  twice($('device-leave'), `The ${things} from your other devices go away here. They stay on the others.`, (button) => act(button, '', { do: 'leave' }, 'This device is not linked any more.'));

  let drawn = '';
  function show(state) {
    const { me, others, at, waiting, problem } = state;
    $('linked').hidden = !me;
    form.hidden = Boolean(me);
    if (!me) {
      name.value ||= state.name;
      server.value ||= state.server;
      $('code').hidden = true;
      return;
    }
    const late = waiting ? ` ${waiting} ${waiting === 1 ? 'change waits' : 'changes wait'} here.` : '';
    $('linked-state').textContent = problem ? `${problem}${late}` : at ? `${me.name} is linked.${late}` : 'Looking for your other devices…';
    $('linked-state').classList.toggle('problem', Boolean(problem));
    // A new list would take away the button that the user is on.
    const list = JSON.stringify([me, others]);
    if (list === drawn) return;
    drawn = list;
    if (others.length) $('code').hidden = true; // The new one is there.
    $('device-list').replaceChildren(make('li', {}, make('span', { textContent: me.name }, make('small', { textContent: 'This device' }))), ...others.map((device) => {
      const button = make('button', { type: 'button', textContent: 'Unlink' });
      button.setAttribute('aria-label', `Unlink ${device.name}`);
      twice(button, `${device.name} loses the ${things} of your other devices the next time it is online.`, () => act(button, '', { do: 'unlink', id: device.id }, `${device.name} is not linked any more.`));
      return make('li', {}, make('span', { textContent: device.name }), button);
    }));
  }

  follow((news) => {
    show(news.state);
    heard(news);
  });
}

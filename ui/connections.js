// The connections to other services. The token goes to the app one time and never comes back to this page.
import { place, plain } from './bridge.js';

/** `change(null)` gives what is connected, and `change({ repo, token })` or `change({ disconnect: true })` changes it. */
export async function connections(change) {
  const $ = (id) => document.getElementById(id);
  const form = $('github');
  const { repo, token } = form.elements;
  const connect = form.querySelector('button');
  const say = (text) => { $('github-note').textContent = text; };

  function list(requests) {
    const item = ({ at, server, tool, what, problem }) => {
      const [li, name, time, more] = ['li', 'b', 'time', 'small'].map((tag) => document.createElement(tag));
      name.textContent = `${server}: ${tool}`;
      time.textContent = new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
      more.textContent = [what, problem || 'Read'].filter(Boolean).join(' · ');
      li.append(name, time, more);
      return li;
    };
    $('gate-list').replaceChildren(...requests.map(item));
    if (!requests.length) $('gate-list').textContent = 'No requests since Dost started.';
  }

  function show({ github, linkedin, requests = [] }) {
    list(requests);
    $('linkedin-on').hidden = !linkedin;
    $('linkedin-state').textContent = linkedin ? `Connected as ${linkedin}.` : '';
    second.querySelector('button').textContent = linkedin ? 'Change' : 'Connect LinkedIn';
    $('github-on').hidden = !github;
    $('github-state').textContent = github ? `Connected to ${github.repo} as ${github.account}. Ask: “GitHub issue 30 ke latest comments batao.”` : '';
    token.required = !github;
    token.placeholder = github ? 'Paste a new token to change it' : 'Paste your token';
    connect.textContent = github ? 'Change' : 'Connect GitHub';
    if (github) repo.value = github.repo;
  }

  const attempt = async (button, wait, work, done, tell = say) => {
    button.disabled = true;
    tell(wait);
    try {
      show(await change(work));
      tell(done);
    } catch (error) {
      tell(plain(error));
    }
    button.disabled = false;
  };

  const second = $('linkedin-form');
  const sayLinkedin = (text) => { $('linkedin-note').textContent = text; };
  second.onsubmit = async (event) => {
    event.preventDefault();
    const field = second.elements.token;
    const work = { linkedin: field.value.trim() };
    field.value = '';
    await attempt(second.querySelector('button'), 'Asking LinkedIn…', work, 'Connected. Dost still asks before each post.', sayLinkedin);
  };
  $('linkedin-off').onclick = (event) => attempt(event.target, '', { linkedinOff: true }, 'Disconnected. The token is gone from this computer.', sayLinkedin);

  form.onsubmit = async (event) => {
    event.preventDefault();
    const work = { repo: repo.value.trim(), token: token.value.trim() };
    token.value = '';
    await attempt(connect, 'Asking GitHub…', work, 'Connected. Dost can read the issues now.');
  };
  $('github-off').onclick = (event) => attempt(event.target, '', { disconnect: true }, `Disconnected. The token is gone from this ${place.device}. You can also delete it on GitHub, under Settings, Developer settings.`);
  // The requests come from the talk with Dost, in another window.
  addEventListener('focus', () => change(null).then(({ requests = [] }) => list(requests), () => {}));
  await change(null).then(show, (error) => say(plain(error)));
}

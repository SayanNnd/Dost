// The connections to other services. The token goes to the app one time and never comes back to this page.
import { plain } from './bridge.js';

/** `change(null)` gives what is connected, and `change({ repo, token })` or `change({ disconnect: true })` changes it. */
export async function connections(change) {
  const $ = (id) => document.getElementById(id);
  const form = $('github');
  const { repo, token } = form.elements;
  const connect = form.querySelector('button');
  const say = (text) => { $('github-note').textContent = text; };

  function show({ github }) {
    $('github-on').hidden = !github;
    $('github-state').textContent = github ? `Connected to ${github.repo} as ${github.account}. Ask: “GitHub issue 30 ke latest comments batao.”` : '';
    token.required = !github;
    token.placeholder = github ? 'Paste a new token to change it' : 'Paste your token';
    connect.textContent = github ? 'Change' : 'Connect GitHub';
    if (github) repo.value = github.repo;
  }

  const attempt = async (button, wait, work, done) => {
    button.disabled = true;
    say(wait);
    try {
      show(await change(work));
      say(done);
    } catch (error) {
      say(plain(error));
    }
    button.disabled = false;
  };

  form.onsubmit = async (event) => {
    event.preventDefault();
    const work = { repo: repo.value.trim(), token: token.value.trim() };
    token.value = '';
    await attempt(connect, 'Asking GitHub…', work, 'Connected. Dost can read the issues now.');
  };
  $('github-off').onclick = (event) => attempt(event.target, '', { disconnect: true }, 'Disconnected. The token is gone from this computer. You can also delete it on GitHub, under Settings, Developer settings.');
  await change(null).then(show, (error) => say(plain(error)));
}

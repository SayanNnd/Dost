// The LinkedIn draft on the Work page. Nothing goes out before the user saw the whole post and pressed the last button.
import { ask, attach, bytes, follow, plain } from './bridge.js';
import { prepare } from './pictures.js';

const $ = (id) => document.getElementById(id);
const make = (tag, props = {}, ...inside) => {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...inside);
  return el;
};
const day = (at) => new Date(at).toLocaleString('en-IN', { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' });
const WHO = { everyone: 'Everyone on LinkedIn', connections: 'Only your connections' };
const size = (n) => (n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : `${Math.ceil(n / 1024)} KB`);

export function post() {
  const box = $('post-text');
  const wish = $('post-wish');
  let now = { stage: 'draft', text: '', past: [], links: [] };
  let check = [];
  let typing = 0; // The timer that saves what the user types.
  let shown = { id: '', url: '' }; // The file on the page.

  const say = (text = '') => { $('post-note').textContent = text; };
  const act = async (what, more = {}) => {
    say();
    try {
      return await ask('post', { do: what, ...more });
    } catch (error) {
      say(plain(error));
    }
  };

  /** Saves the last letters before something else happens to the draft. */
  async function settle() {
    clearTimeout(typing);
    typing = 0;
    if (box.value !== now.text) await act('type', { text: box.value });
  }
  box.oninput = () => {
    check = [];
    grow();
    count();
    clearTimeout(typing);
    typing = setTimeout(settle, 400);
  };
  box.onblur = settle;

  function grow() {
    box.style.height = 'auto';
    box.style.height = `${box.scrollHeight + 2}px`;
  }
  function count() {
    const letters = [...box.value.trim()].length;
    $('post-count').textContent = letters ? `${letters} of ${now.most ?? 3000} letters` : '';
    $('post-count').classList.toggle('problem', letters > (now.most ?? 3000));
  }

  $('post-write').onsubmit = async (event) => {
    event.preventDefault();
    const text = wish.value.trim();
    if (!text) return wish.focus();
    await settle();
    const button = $('post-write').querySelector('button');
    button.disabled = box.disabled = true;
    say('Dost writes…');
    try {
      check = await ask('post', { do: 'write', wish: text }) ?? [];
      wish.value = '';
      say();
      draw();
    } catch (error) {
      say(plain(error));
    }
    button.disabled = false;
    box.disabled = busy();
  };

  // ---------------------------------------------------------------- the picture or the video

  $('post-attach').onclick = () => $('post-file').click();
  $('post-file').onchange = async () => {
    const [file] = $('post-file').files;
    $('post-file').value = ''; // The same file can be chosen again.
    if (!file) return;
    await settle();
    say(file.size > 20 * 1048576 ? 'Dost copies the file…' : '');
    try {
      // A picture gets smaller, and loses what a camera hides in it, such as the place.
      const picture = file.type.startsWith('image/') && file.type !== 'image/gif';
      const blob = picture ? (await prepare(file)).blob : file;
      await attach('post_file', picture ? file.name.replace(/\.\w+$/, '.jpg') : file.name, new Uint8Array(await blob.arrayBuffer()));
      say();
    } catch (error) {
      say(plain(error));
    }
  };

  async function show(media) {
    if (media?.id === shown.id) return;
    if (shown.url) URL.revokeObjectURL(shown.url);
    shown = { id: media?.id ?? '', url: '' };
    $('post-media').replaceChildren();
    if (!media) return;
    const mine = shown;
    const type = media.kind === 'video' ? 'video/mp4' : media.name.endsWith('.gif') ? 'image/gif' : media.name.endsWith('.png') ? 'image/png' : 'image/jpeg';
    const file = await bytes('post_media').catch(() => null);
    if (mine !== shown) return;
    if (!file) return $('post-media').replaceChildren(make('p', { className: 'problem', textContent: 'This file is not here any more. Choose it again.' }));
    shown.url = URL.createObjectURL(new Blob([file], { type }));
    $('post-media').replaceChildren(picture(media));
  }
  const picture = (media) => (media.kind === 'video' ? make('video', { src: shown.url, controls: true, preload: 'metadata' }) : make('img', { src: shown.url, alt: media.name }));

  // ---------------------------------------------------------------- the last look

  const last = $('post-last');
  $('post-look').onclick = async () => {
    await settle();
    const seen = await act('look');
    if (!seen) return;
    const go = make('button', { type: 'button', className: 'key go', textContent: 'Post this on LinkedIn now' });
    go.onclick = async () => {
      last.close();
      // The page sends back exactly what the user saw. When anything changed since then, Dost posts nothing.
      await act('post', { seen });
    };
    const no = make('button', { type: 'button', className: 'key', textContent: 'Not now', onclick: () => last.close() });
    const urls = now.links.map((link) => make('li', { textContent: link }));
    last.replaceChildren(
      make('header', {}, make('b', { textContent: seen.account.name }), make('small', { textContent: WHO[seen.audience] })),
      make('p', { className: 'words', textContent: seen.text }),
      ...(seen.media && shown.url ? [picture(seen.media)] : []),
      ...(seen.media ? [make('small', { textContent: `${seen.media.kind === 'video' ? 'Video' : 'Picture'}: ${seen.media.name}, ${size(seen.media.size)}` })] : []),
      ...(urls.length ? [make('small', { textContent: urls.length === 1 ? 'This link is in the post:' : 'These links are in the post:' }), make('ul', {}, ...urls)] : []),
      make('footer', {}, go, no),
    );
    last.showModal();
    no.focus(); // Enter must not post by accident.
  };

  // ---------------------------------------------------------------- the other buttons

  $('post-audience').onchange = async () => { await settle(); act('audience', { audience: $('post-audience').value }); };
  $('post-detach').onclick = () => act('detach');
  $('post-undo').onclick = async () => { await settle(); check = []; act('undo'); };
  $('post-stop').onclick = () => act('stop');
  $('post-there').onclick = () => act('found', { there: true });
  $('post-missing').onclick = () => act('found', { there: false });
  $('post-copy').onclick = async () => {
    await navigator.clipboard.writeText(box.value);
    $('post-copy').textContent = 'Copied';
    setTimeout(() => { $('post-copy').textContent = 'Copy the text'; }, 1500);
  };
  const clear = $('post-clear');
  clear.onclick = () => {
    if (clear.dataset.sure) { check = []; act('clear'); }
    clear.dataset.sure = clear.dataset.sure ? '' : 'yes';
    clear.textContent = clear.dataset.sure ? 'Click again to delete' : 'Delete the draft';
    if (clear.dataset.sure) setTimeout(() => { clear.dataset.sure = ''; clear.textContent = 'Delete the draft'; }, 4000);
  };

  // ---------------------------------------------------------------- drawing

  const busy = () => ['sending', 'sent', 'unsure'].includes(now.stage);

  function draw() {
    const { stage, text, audience, media, account, problem, link, past, canUndo } = now;
    document.getElementById('post').dataset.stage = stage;
    if (!typing && box.value !== text) box.value = text;
    grow();
    count();
    const has = Boolean(text.trim() || media);
    wish.placeholder = has ? 'What should change? For example: make it shorter' : 'What is it about? For example: today’s demo of Dost';
    $('post-write').querySelector('button').textContent = has ? 'Change it' : 'Write a draft';
    for (const el of [box, wish, $('post-audience'), $('post-attach'), $('post-detach')]) el.disabled = busy();
    $('post-audience').value = audience ?? 'everyone';
    $('post-attach').hidden = Boolean(media);
    $('post-chip').hidden = !media;
    if (media) $('post-chip').querySelector('span').textContent = `${media.name}, ${size(media.size)}`;
    show(media);
    $('post-check').hidden = !check.length;
    $('post-check').textContent = check.length ? `Check this: ${check.join(', ')}. You did not say it.` : '';
    $('post-undo').hidden = !canUndo || busy();
    $('post-copy').hidden = $('post-clear').hidden = !has || busy();
    $('post-look').hidden = !text.trim() || busy();
    $('post-look').disabled = !account;
    $('post-account').hidden = Boolean(account) || !text.trim();
    $('post-how').hidden = !['sending', 'sent'].includes(stage);
    $('post-how').querySelector('span').textContent = stage === 'sending' ? 'Dost gets the post ready. Nothing is public yet.' : 'The post is on its way. Dost waits for the answer of LinkedIn.';
    $('post-stop').hidden = stage !== 'sending';
    $('post-problem').hidden = !problem;
    $('post-problem').textContent = problem ?? '';
    $('post-unsure').hidden = stage !== 'unsure';
    const done = $('post-done');
    done.hidden = stage !== 'posted';
    if (stage === 'posted') done.replaceChildren(link ? 'It is on LinkedIn. ' : 'You found it on LinkedIn. ', ...(link ? [make('a', { href: link, target: '_blank', rel: 'noreferrer', textContent: 'Open the post' })] : []));
    $('post-past').hidden = !past?.length;
    $('post-past').querySelector('ul').replaceChildren(...(past ?? []).map((old) => {
      const words = make('span', { textContent: old.text.split('\n')[0] });
      return make('li', {}, make('time', { textContent: day(old.at) }), words, ...(old.link ? [make('a', { href: old.link, target: '_blank', rel: 'noreferrer', textContent: 'Open' })] : [make('small', { textContent: 'You found it' })]));
    }));
  }

  follow('post_watch', (state) => {
    now = state;
    if (last.open && state.stage !== 'draft' && state.stage !== 'failed') last.close();
    draw();
  });
  draw();
  return {
    show: () => requestAnimationFrame(grow), // A hidden page has no height.
    /** From the chat: an answer becomes the draft. */
    take: async (text) => { await settle(); check = []; await act('take', { text }); },
  };
}

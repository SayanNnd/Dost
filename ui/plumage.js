// The small windows over the screen (the cursor, the frame and the drawing) have the colour of the bird.
// The floating window saves it (see overlay.js), and all windows of Dost share this store.
const wear = () => {
  const color = localStorage.getItem('plumage');
  if (/^#[0-9a-f]{6}$/i.test(color)) document.documentElement.style.setProperty('--bird', color);
};
wear();
addEventListener('storage', wear);

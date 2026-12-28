// The pictures that the user attaches in Chat. Only a file that they choose or paste comes here: this page cannot take a picture of the screen.
const LARGEST = 20 * 1024 * 1024;
const SIDE = 2048; // Small print on a bill stays readable.
const SMALLEST = 24;
export const TYPES = ['image/jpeg', 'image/png', 'image/webp'];

/** The first bytes say what a file is. Its name and its type can be wrong. */
async function kind(file) {
  const b = new Uint8Array(await file.slice(0, 12).arrayBuffer());
  const text = (from, to) => String.fromCharCode(...b.slice(from, to));
  if (b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) return 'jpeg';
  if (text(1, 4) === 'PNG') return 'png';
  if (text(0, 4) === 'RIFF' && text(8, 12) === 'WEBP') return 'webp';
  return text(0, 4) === '%PDF' ? 'pdf' : '';
}

/** Makes a smaller JPEG of it. That also removes what a camera hides in the file, such as the place. Throws a text for the user. */
export async function prepare(file) {
  if (file.size > LARGEST) throw new Error('This file is larger than 20 MB.');
  const is = await kind(file);
  if (is === 'pdf') throw new Error('Chat takes pictures only. For a PDF bill, use “Read a paper” on Home.');
  if (!is) throw new Error('This is not a JPEG, PNG or WebP picture.');
  let picture;
  try {
    picture = await createImageBitmap(file, { imageOrientation: 'from-image' });
  } catch {
    throw new Error('This picture is damaged and cannot be opened.');
  }
  const { width, height } = picture;
  if (Math.min(width, height) < SMALLEST) throw new Error('This picture is too small to read.');
  const scale = Math.min(1, SIDE / Math.max(width, height));
  const canvas = new OffscreenCanvas(Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale)));
  const pen = canvas.getContext('2d');
  pen.fillStyle = '#fff'; // JPEG has no transparent parts.
  pen.fillRect(0, 0, canvas.width, canvas.height);
  pen.imageSmoothingQuality = 'high';
  pen.drawImage(picture, 0, 0, canvas.width, canvas.height);
  picture.close();
  const blob = await canvas.convertToBlob({ type: 'image/jpeg', quality: 0.88 });
  return { id: crypto.randomUUID(), name: file.name && file.name !== 'image.png' ? file.name : 'Pasted picture', blob };
}

export const dataUrl = (blob) => new Promise((done, fail) => {
  const reader = new FileReader();
  reader.onload = () => done(reader.result);
  reader.onerror = () => fail(reader.error);
  reader.readAsDataURL(blob);
});

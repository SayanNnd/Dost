// Draws over the screen what the app sends: see `draw` in windows.rs. All numbers are real pixels of the display.
const svg = document.querySelector('svg');
const COLORS = { orange: '#ff7a1a', red: '#ef2b2d', green: '#19a34a', blue: '#2676ff', yellow: '#ffd21f', purple: '#9b4dff', white: '#ffffff', black: '#15110e' };
/** The colour that the user named, or the one of the bird. */
const paint = (name) => COLORS[name] ?? (getComputedStyle(document.documentElement).getPropertyValue('--bird').trim() || COLORS.orange);
/** A dark edge for a light colour, and a white edge for all others. */
function edge(color) {
  const [r, g, b] = [1, 3, 5].map((i) => (parseInt(color.slice(i, i + 2), 16) / 255) ** 2.2);
  return r * 0.2126 + g * 0.7152 + b * 0.0722 > 0.5 ? '#15110e' : '#ffffff';
}

function add(tag, attributes, words) {
  const node = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value);
  if (words) node.textContent = words;
  svg.append(node);
  return node;
}

/** The box around some points. */
function around(points) {
  const [xs, ys] = [points.map((p) => p[0]), points.map((p) => p[1])];
  const [x, y] = [Math.min(...xs), Math.min(...ys)];
  return { x, y, width: Math.max(...xs) - x, height: Math.max(...ys) - y };
}

const straight = (points) => 'M' + points.map((p) => p.join(' ')).join('L');

/** Through all points, softly. */
function soft(points) {
  if (points.length < 3) return straight(points);
  let path = `M${points[0].join(' ')}`;
  for (let i = 0; i + 1 < points.length; i++) {
    const [a, b, c, d] = [points[i - 1] ?? points[i], points[i], points[i + 1], points[i + 2] ?? points[i + 1]];
    path += `C${b[0] + (c[0] - a[0]) / 6} ${b[1] + (c[1] - a[1]) / 6} ${c[0] - (d[0] - b[0]) / 6} ${c[1] - (d[1] - b[1]) / 6} ${c[0]} ${c[1]}`;
  }
  return path;
}

function arrow([from, to], size) {
  const turn = Math.atan2(to[1] - from[1], to[0] - from[0]);
  const wing = (side) => [to[0] - size * Math.cos(turn + side), to[1] - size * Math.sin(turn + side)];
  return [straight([from, to]), straight([wing(0.5), to, wing(-0.5)])];
}

/** The lines of a mark. A mark on an item has a box, and all others have points. */
function lines({ shape, box, points }, unit, screen) {
  const gap = box ? 7 * unit : 0;
  const b = box ?? around(points);
  const [left, top, right, bottom] = [b.x - gap, b.y - gap, b.x + b.width + gap, b.y + b.height + gap];
  if (shape === 'circle') {
    // A ring through the corners of a long item would be far too high, so it is only a little larger than the item.
    const [rx, ry] = [(right - left) / 2 + (box ? 5 * unit : 0), (bottom - top) / 2 + (box ? 5 * unit : 0)];
    const [cx, cy] = [(left + right) / 2, (top + bottom) / 2];
    return [`M${cx - rx} ${cy}A${rx} ${ry} 0 1 1 ${cx + rx} ${cy}A${rx} ${ry} 0 1 1 ${cx - rx} ${cy}`];
  }
  if (shape === 'box') return [straight([[left, top], [right, top], [right, bottom], [left, bottom], [left, top]])];
  if (shape === 'underline') return [straight(box ? [[left, bottom], [right, bottom]] : points)];
  if (shape === 'arrow') {
    if (!box) return arrow([points[0], points.at(-1)], 22 * unit);
    // From the side with more room.
    const long = 110 * unit;
    const to = [(left + right) / 2, 0];
    const below = screen.height - bottom > top;
    to[1] = below ? bottom : top;
    const side = to[0] > screen.width / 2 ? -1 : 1;
    return arrow([[to[0] + side * long * 0.6, to[1] + (below ? long : -long)], to], 22 * unit);
  }
  if (shape === 'curve') return [soft(points ?? [[left, bottom], [right, bottom]])];
  if (shape === 'line') return [straight(points ?? [[left, bottom], [right, bottom]])];
  return [];
}

function draw(mark, screen, unit, delay) {
  const color = paint(mark.color);
  const paths = lines(mark, unit, screen);
  let room = mark.box ?? around(mark.points);
  for (const [width, stroke] of [[9, edge(color)], [5.5, color]]) {
    for (const d of paths) {
      const node = add('path', { d, class: 'line', pathLength: 1, stroke, 'stroke-width': width * unit, style: `animation-delay:${delay}ms` });
      const own = node.getBBox();
      const [right, bottom] = [Math.max(room.x + room.width, own.x + own.width), Math.max(room.y + room.height, own.y + own.height)];
      const [x, y] = [Math.min(room.x, own.x), Math.min(room.y, own.y)];
      room = { x, y, width: right - x, height: bottom - y };
    }
  }
  if (!mark.text) return;
  const size = (mark.shape === 'text' && !mark.box ? 34 : 24) * unit;
  const style = `font-size:${size}px;fill:${color};stroke:${edge(color)};paint-order:stroke;animation-delay:${delay + 200}ms`;
  const words = add('text', { style, 'stroke-width': 5 * unit, 'text-anchor': 'middle' }, mark.text);
  const long = words.getBBox().width / 2 + 8 * unit;
  // Above the mark, or below it when there is no room. Text without a mark is at its own place.
  const free = mark.shape === 'text' && !mark.box;
  const above = room.y - 14 * unit;
  const y = free ? room.y : above > size ? above : room.y + room.height + size + 8 * unit;
  words.setAttribute('x', Math.min(Math.max(room.x + room.width / 2, long), Math.max(screen.width - long, long)));
  words.setAttribute('y', Math.min(Math.max(y, size), screen.height - 10 * unit));
}

function show(drawing) {
  if (!drawing?.keep) svg.replaceChildren();
  if (!drawing) return;
  const { area, marks } = drawing;
  svg.setAttribute('viewBox', `0 0 ${area.width} ${area.height}`);
  const unit = devicePixelRatio;
  marks.forEach((mark, i) => {
    const box = mark.box && { ...mark.box, x: mark.box.x - area.x, y: mark.box.y - area.y };
    const points = mark.points?.map(([x, y]) => [x - area.x, y - area.y]);
    draw({ ...mark, box, points }, area, unit, Math.min(i, 12) * 180);
  });
}

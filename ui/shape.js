const SVG = 'http://www.w3.org/2000/svg';

/** A round shape with soft waves on its edge, like a cookie. `depth` is how deep the waves go, as a part of the radius. */
export function cookie(waves, depth) {
  const points = Array.from({ length: 240 }, (_, i) => {
    const angle = (i / 240) * 2 * Math.PI;
    const far = 50 * (1 - depth + depth * Math.cos(waves * angle));
    return `${(50 + far * Math.cos(angle)).toFixed(2)} ${(50 + far * Math.sin(angle)).toFixed(2)}`;
  });
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('viewBox', '0 0 100 100');
  svg.setAttribute('class', 'shape');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS(SVG, 'path');
  path.setAttribute('d', `M${points.join('L')}Z`);
  svg.append(path);
  return svg;
}

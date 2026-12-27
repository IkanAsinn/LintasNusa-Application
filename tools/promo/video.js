// Draws frame n of the promo video, 1080 by 1920 at 24 per second, cut on the bars of the music. "Soliloquy" (84 a minute) leads up to the
// title, where "The Hope" (bars of 2.09 s) comes in; it lifts again 8 bars later and gets calm after 16.
const W = 1080, H = 1920, INK = '#0e1622', GOLD = '#fab338', RED = '#cc3324', CREAM = '#fff2db', SOFT = '#a8baCF';
const cv = document.getElementById('c'), g = cv.getContext('2d');
const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const ease = t => 1 - Math.pow(1 - clamp(t), 3), both = t => { t = clamp(t); return t * t * (3 - 2 * t); };
const mix = (a, b, t) => a + (b - a) * t;
let prof, demg, osm, roads, clips = {}, title;
const load = src => new Promise((ok, no) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => no(new Error(src)); i.src = src; });
async function setup() {
  const fonts = [new FontFace('BC', 'url(barlow.ttf)'), new FontFace('IN', 'url(inter.otf)')];
  for (const f of fonts) document.fonts.add(await f.load());
  roads = await (await fetch('map/roads.json')).json();
  for (const k in roads) roads[k] = roads[k].map(([w, q]) => { let x0 = 1e9, x1 = -1e9, y0 = 1e9, y1 = -1e9; for (let i = 0; i < q.length; i += 2) { x0 = Math.min(x0, q[i]); x1 = Math.max(x1, q[i]); y0 = Math.min(y0, q[i + 1]); y1 = Math.max(y1, q[i + 1]); } return { w, q, x0, x1, y0, y1 }; });
  clips = await (await fetch('/clips.json')).json();
  title = await load('/godot/assets/logo/title.svg');
  for (const [k, set] of [['profile', x => prof = x], ['dem', x => demg = x], ['semanggi', x => osm = x]]) set(await (await fetch(`map/${k}.json`)).json());
}
// A picture of a clip, or nothing while it has not been recorded.
async function picture(name, n) {
  const c = clips[name]; return c && c.frames ? load(`/clips/${name}/c${String(clamp(Math.round(n), 0, c.frames - 1)).padStart(4, '0')}.png`) : null;
}
async function footage(name, n, x, y, w, h) {
  const im = await picture(name, n);
  if (!im) { g.fillStyle = '#26313f'; g.fillRect(x, y, w, h); g.fillStyle = SOFT; g.font = '40px IN'; g.textAlign = 'center'; g.fillText(name, x + w / 2, y + h / 2); return; }
  const s = Math.max(w / im.width, h / im.height), sw = w / s, sh = h / s;
  g.imageSmoothingQuality = 'high'; g.filter = name === 'o_hujan' ? 'brightness(1.28) contrast(1.2) saturate(1.1)' : 'none';
  g.drawImage(im, (im.width - sw) / 2, (im.height - sh) / 2, sw, sh, x, y, w, h); g.filter = 'none';
}
// Lines of the map: k pixels per kilometre around the point (cx, cy).
function map(cx, cy, k, x, y, w, h, reveal = 1) {
  g.save(); g.beginPath(); g.rect(x, y, w, h); g.clip(); g.fillStyle = INK; g.fillRect(x, y, w, h);
  const X = v => x + w / 2 + (v - cx) * k, Y = v => y + h / 2 - (v - cy) * k, hx = w / 2 / k, hy = h / 2 / k;
  const lines = (set, edge, front) => {
    for (const r of set) {
      if (r.x1 < cx - hx || r.x0 > cx + hx || r.y1 < cy - hy || r.y0 > cy + hy || r.x0 > front) continue;
      const px = r.w / 1000 * k, wide = Math.max(px, r.w > 8.5 ? 3.2 : 2);
      g.lineWidth = edge ? wide + 5 : wide; g.strokeStyle = edge ? '#33475e' : r.w > 8.5 && k < 40 ? GOLD : k > 60 ? '#e9e4d6' : '#ff8d3a';
      const skip = k < 1 ? 4 : 2; g.beginPath(); g.moveTo(X(r.q[0]), Y(r.q[1]));
      for (let i = skip; i < r.q.length - 2; i += skip * (skip > 2 ? 1 : 1)) if (i % 2 === 0) g.lineTo(X(r.q[i]), Y(r.q[i + 1]));
      g.lineTo(X(r.q[r.q.length - 2]), Y(r.q[r.q.length - 1])); g.stroke();
    }
  };
  g.lineJoin = g.lineCap = 'round';
  const front = mix(10560, 12780, reveal), sets = [roads.sumatra, roads.java];
  if (k > 60) for (const s of sets) lines(s, true, front);
  if (k < 40) { g.shadowColor = '#ff7a1e'; g.shadowBlur = 0; }
  for (const s of sets) lines(s, false, front);
  g.restore(); return { X, Y };
}
function dot(x, y, r, pulse) {
  g.save(); g.strokeStyle = GOLD; g.globalAlpha = 1 - pulse; g.lineWidth = 5; g.beginPath(); g.arc(x, y, r + pulse * 44, 0, 7); g.stroke(); g.globalAlpha = 1;
  g.fillStyle = RED; g.strokeStyle = CREAM; g.lineWidth = 6; g.beginPath(); g.arc(x, y, r, 0, 7); g.fill(); g.stroke(); g.restore();
}
const seam = y => { g.fillStyle = INK; g.fillRect(0, y - 5, W, 10); };
const shade = (y, h, a, b) => { const p = g.createLinearGradient(0, y, 0, y + h); p.addColorStop(0, `rgba(8,13,20,${a})`); p.addColorStop(1, `rgba(8,13,20,${b})`); g.fillStyle = p; g.fillRect(0, y, W, h); };
async function rows(list, n) {
  g.fillStyle = INK; g.fillRect(0, 0, W, H);
  for (let i = 0; i < 3; i++) { const [name, from, skip = 0] = list[i]; if (n < from) continue; const a = ease((n - from) / 9), side = i % 2 ? 1 : -1; await footage(name, n - from + skip, side * (1 - a) * W, i * 640, W, 640); }
  seam(640); seam(1280);
}
const S5 = 24 * 5 * 240 / 84, sol = b => Math.round(S5 * b / 5), at = b => Math.round(S5 + b * 50.16);
const T = { ex: sol(2), bk: sol(3.5), ti: sol(5), is: at(2), ss: at(4), hi: at(7), co: at(11), c2: at(13.5), my: at(16), en: at(18.5), end: at(21.1) };
function type(text, y, t, o = {}) {   // a line that comes up out of a blur
  const a = both(t), { size = 112, font = 'BC', color = CREAM, x = W / 2, align = 'center', space = 0, alpha = 1 } = o; if (a <= 0) return;
  g.save(); g.globalAlpha = a * alpha; g.font = `${size}px ${font}`; g.letterSpacing = `${space + (1 - a) * size * .12}px`; g.textAlign = align; g.shadowColor = 'rgba(0,0,0,.85)'; g.shadowBlur = size * .28; g.fillStyle = color;
  text.split('\n').forEach((l, i) => g.fillText(l, x + (align === 'center' ? space / 2 : 0), y + i * size * 1.2)); g.restore();
}
const small = (text, y, t, o = {}) => type(text, y, t, { size: 34, font: 'IN', space: 5, color: SOFT, ...o });
const black = a => { if (a > 0) { g.fillStyle = `rgba(0,0,0,${clamp(a)})`; g.fillRect(0, 0, W, H); } };
// The view beside the exhaust, closer than it was filmed.
async function low(n) {
  const im = await picture('o_ex', n); if (!im) return footage('o_ex', n, 0, 0, W, H);
  const q = im.width / W, sw = 880, sx = 2 + 2 * Math.sin(n * 1.9), sy = 128 + 2.5 * Math.sin(n * 2.7 + 1);
  g.imageSmoothingQuality = 'high'; g.drawImage(im, sx * q, sy * q, sw * q, sw * q * H / W, 0, 0, W, H);
}
// Filmed from another bike: a hum of the engine, bumps, and a slow sway.
async function ride(n) {
  const w = (f, p) => Math.sin(n * f + p), bump = Math.exp(-((n + 9) % 37) / 5) * Math.cos(n * 2.2);
  const x = 7 * w(.21, 0) + 4 * w(1.13, 2) + 2.5 * w(2.61, 1), y = 6 * w(.17, 1) + 5 * w(1.47, .4) + 3.5 * w(2.83, 2) + 15 * bump, r = .0035 * w(.19, 3) + .0016 * w(1.31, 1) + .003 * bump;
  g.save(); g.translate(W / 2 + x, H / 2 + y); g.rotate(r); g.scale(1.055, 1.055); g.translate(-W / 2, -H / 2); await footage('o_motor', n, 0, 0, W, H); g.restore();
}
async function open(clip, t, len, from = 0) { if (clip === 'o_ex') await low(t + from); else if (clip === 'o_motor') await ride(t + from); else await footage(clip, t + from, 0, 0, W, H); const v = g.createRadialGradient(W / 2, H / 2, 500, W / 2, H / 2, 1200); v.addColorStop(0, 'rgba(0,0,0,0)'); v.addColorStop(1, 'rgba(0,0,0,.5)'); g.fillStyle = v; g.fillRect(0, 0, W, H); black(both((t - (len - 26)) / 20)); }
// Heights of the satellite data, metres east and north of C.
const C = { lat: -.9497, lon: 100.5135 }, KM = 111319.5, KN = 110574;
function height(x, y) {
  const c = clamp((C.lon + x / KM - demg.w) / demg.step, 0, demg.cols - 1.001), r = clamp((demg.n - C.lat - y / KN) / demg.step, 0, demg.rows - 1.001), i = r | 0, j = c | 0, u = r - i, v = c - j, h = demg.h, w = demg.cols;
  return h[i * w + j] * (1 - u) * (1 - v) + h[i * w + j + 1] * (1 - u) * v + h[i * w + w + j] * u * (1 - v) + h[i * w + w + j + 1] * u * v;
}
const tint = (z, a = 1) => { const s = clamp((z - 250) / 1000), p = [[24, 96, 110], [38, 184, 173], [250, 179, 56], [255, 242, 219]], k = Math.min(2, s * 3 | 0), f = s * 3 - k; return `rgba(${p[k].map((c, i) => Math.round(mix(c, p[k + 1][i], f))).join()},${a})`; };
function hills(pitch, turn, k, cy, lines, road, base) {
  const sp = Math.sin(pitch), cp = Math.cos(pitch), ct = Math.cos(turn), st = Math.sin(turn), half = W / 2 / k + 100, deep = 3400, ROWS = 96, N = 170;
  const pt = (u, v) => [u * ct - v * st, u * st + v * ct], Yp = (v, z) => cy - (v * sp + (z - base) * cp) * k;
  // The road, cut into pieces by how far away they are.
  const near = Array.from({ length: ROWS + 1 }, () => []), last = Math.floor(prof.s.length * clamp(road));
  for (let i = 1; i < last; i++) { const q = j => { const x = (prof.lon[j] - C.lon) * KM, y = (prof.lat[j] - C.lat) * KN; return [x * ct + y * st, -x * st + y * ct, prof.up[j]]; }, a = q(i - 1), b = q(i); if (Math.abs(a[0]) > half + 300 || Math.abs(a[1]) > deep) continue; const r = clamp(Math.ceil((deep - Math.min(a[1], b[1])) / (2 * deep) * (ROWS - 1)), 0, ROWS); near[r].push([a, b]); }
  g.lineJoin = g.lineCap = 'round';
  for (let r = 0; r < ROWS; r++) {
    const v = mix(deep, -deep, r / (ROWS - 1)), xs = [], ys = [], zs = [];
    for (let i = 0; i <= N; i++) { const u = mix(-half, half, i / N), [x, y] = pt(u, v), z = height(x, y); xs.push(W / 2 + u * k); ys.push(Yp(v, z)); zs.push(z); }
    if (lines > 0) {
      g.beginPath(); g.moveTo(xs[0], H); for (let i = 0; i <= N; i++) g.lineTo(xs[i], ys[i]); g.lineTo(xs[N], H); g.closePath(); g.fillStyle = INK; g.globalAlpha = lines; g.fill(); g.globalAlpha = 1;
      const p = g.createLinearGradient(xs[0], 0, xs[N], 0), fog = mix(.35, 1, r / ROWS); for (let i = 0; i <= N; i += 10) p.addColorStop(i / N, tint(zs[i], fog * lines));
      g.beginPath(); for (let i = 0; i <= N; i++) i ? g.lineTo(xs[i], ys[i]) : g.moveTo(xs[i], ys[i]); g.strokeStyle = p; g.lineWidth = 2.2; g.stroke();
    }
    if (lines < 1) for (let i = r % 2; i <= N; i += 2) { g.fillStyle = tint(zs[i], (1 - lines) * .95); g.fillRect(xs[i] - 3, ys[i] - 3, 6, 6); }
    if (near[r].length) { g.strokeStyle = GOLD; g.lineWidth = 9; g.shadowColor = '#ff7a1e'; g.shadowBlur = 16; g.beginPath(); for (const [a, b] of near[r]) { g.moveTo(W / 2 + a[0] * k, Yp(a[1], a[2] + 6)); g.lineTo(W / 2 + b[0] * k, Yp(b[1], b[2] + 6)); } g.stroke(); g.shadowBlur = 0; }
  }
}
function chart(x, y, w, h, t, mark, alpha) {
  const n = prof.s.length, X = i => x + w * prof.s[i] / prof.s[n - 1], Y = z => y + h - h * (z - 100) / 1100;
  g.save(); g.globalAlpha = alpha; g.font = '28px IN'; g.textAlign = 'left'; g.lineWidth = 1.5;
  for (const z of [200, 600, 1000]) { g.strokeStyle = 'rgba(168,186,207,.25)'; g.beginPath(); g.moveTo(x, Y(z)); g.lineTo(x + w, Y(z)); g.stroke(); g.fillStyle = SOFT; g.fillText(`${z.toLocaleString('en')} m`, x, Y(z) - 9); }
  const last = Math.floor((n - 1) * clamp(t)), p = g.createLinearGradient(0, y, 0, y + h); p.addColorStop(0, 'rgba(250,179,56,.35)'); p.addColorStop(1, 'rgba(250,179,56,0)');
  g.beginPath(); g.moveTo(x, y + h); for (let i = 0; i <= last; i += 2) g.lineTo(X(i), Y(prof.up[i])); g.lineTo(X(last), y + h); g.fillStyle = p; g.fill();
  g.beginPath(); for (let i = 0; i <= last; i += 2) i ? g.lineTo(X(i), Y(prof.up[i])) : g.moveTo(X(i), Y(prof.up[i])); g.strokeStyle = GOLD; g.lineWidth = 6; g.lineJoin = 'round'; g.stroke();
  g.fillStyle = '#7ff0e6'; for (let i = 0; i <= Math.min(n - 1, last + 60); i += 26) { g.beginPath(); g.arc(X(i), Y(prof.sat[i]), 5, 0, 7); g.fill(); }
  g.restore(); if (mark !== null && alpha > .9) dot(X(mark), Y(prof.up[mark]), 15, .6);
}
const along = p => { let b = 0, d = 9; prof.lat.forEach((a, i) => { const q = Math.hypot(a - p[1], prof.lon[i] - p[2]); if (q < d) { d = q; b = i; } }); return b; };
// The raw map data of Semanggi: k pixels a metre, the middle at (e, n) metres from the car.
const CLASSES = { motorway: 11, trunk: 13, primary: 11, secondary: 9, tertiary: 7, residential: 5, service: 3.5, unclassified: 5, motorway_link: 6, trunk_link: 6, primary_link: 6, secondary_link: 6 };
function data(o, k, e, n, x, y, w, h) {
  g.save(); g.beginPath(); g.rect(x, y, w, h); g.clip(); g.fillStyle = INK; g.fillRect(x, y, w, h);
  const X = lo => x + w / 2 + ((lo - o[1]) * KM * Math.cos(o[0] * Math.PI / 180) - e) * k, Y = la => y + h / 2 - ((la - o[0]) * KN - n) * k;
  g.strokeStyle = '#3d556f'; g.fillStyle = '#17263a'; g.lineWidth = 1.6;
  for (const [f] of osm.buildings) { g.beginPath(); for (let i = 0; i < f.length; i += 2) g.lineTo(X(f[i + 1]), Y(f[i])); g.closePath(); g.fill(); g.stroke(); }
  g.lineJoin = g.lineCap = 'round';
  for (const pass of [0, 1]) for (const [c, , f, lanes, br] of [...osm.roads].sort((a, b) => (CLASSES[a[0]] || 1) - (CLASSES[b[0]] || 1))) { const m = CLASSES[c]; if (!m) continue; const wide = (Number(lanes) ? lanes * 3.4 : m) * k; g.lineWidth = pass ? wide : wide + 6; g.strokeStyle = pass ? (m > 8 ? GOLD : m > 5.5 ? '#f28a26' : '#e9e4d6') : '#0a111b'; g.beginPath(); for (let i = 0; i < f.length; i += 2) g.lineTo(X(f[i + 1]), Y(f[i])); g.stroke(); }
  g.restore();
}
async function shot(name, n, x, y, w, h, k = 1) {   // a part of the picture at its own scale, so that it fits the map beside it
  const im = await picture(name, n); if (!im) return footage(name, n, x, y, w, h);
  const s = W / im.width; g.filter = 'brightness(.72) contrast(1.5) saturate(1.4)'; g.drawImage(im, (im.width - w / s) / 2, (im.height - h / s) / 2, w / s, h / s, x, y, w, h); g.filter = 'none';
}
const TOP = { wide: 760, e: -150, n: 30 };
async function draw(n) {
  g.setTransform(1, 0, 0, 1, 0, 0); g.globalAlpha = 1; g.fillStyle = '#000'; g.fillRect(0, 0, W, H);
  if (n < T.ex) return open('o_drone', n, T.ex, 4);
  if (n < T.bk) return open('o_ex', n - T.ex, T.bk - T.ex, 4);
  if (n < T.ti) return open('o_motor', n - T.bk, T.ti - T.bk, 4);
  if (n < T.is) {
    const t = n - T.ti, a = both(t / 5), s = mix(1.10, 1.0, ease(t / 60)) * (1 + t * .0002), out = both((t - (T.is - T.ti - 12)) / 12);
    const p = g.createRadialGradient(W / 2, 900, 20, W / 2, 900, 900); p.addColorStop(0, `rgba(242,138,38,${.34 * Math.exp(-t / 26) + .07})`); p.addColorStop(1, 'rgba(0,0,0,0)'); g.fillStyle = p; g.fillRect(0, 0, W, H);
    g.save(); g.globalAlpha = a * (1 - out); g.translate(W / 2, 900); g.scale(s, s); g.drawImage(title, -450, -75, 900, 900 * title.height / title.width); g.restore();
    return small('JAVA AND SUMATRA, ONE TO ONE', 1140, (t - 26) / 14, { size: 36, alpha: 1 - out, color: CREAM });
  }
  if (n < T.ss) {
    const t = n - T.is, z = both((t - 62) / 40), k = .468 * Math.pow(30, z), c0 = [11669, -158], c1 = [106.8145 * 111.3195, -686.0], m = map(mix(c0[0], c1[0], both(z * 1.6)), mix(c0[1], c1[1], both(z * 1.6)), k, 0, 0, W, H, both(t / 46) * 1.02);
    type('Two islands.', 420, (t - 4) / 12, { alpha: 1 - z }); small('EVERY LINE IS A ROAD YOU CAN DRIVE', 1500, (t - 20) / 14, { alpha: 1 - z }); return;
  }
  if (n < T.hi) {
    const t = n - T.ss, len = T.hi - T.ss, half = len / 2, o = clips.o_top && clips.o_top.csv ? clips.o_top.csv[0].slice(1, 3) : [-6.2197, 106.8145], k = W / TOP.wide;
    if (t < half) {
      data(o, k, TOP.e, TOP.n, 0, 0, 540, H); await shot('o_top', t, 540, 0, 540, H); g.fillStyle = CREAM; g.fillRect(538, 0, 4, H);
      shade(0, 520, .85, 0); type('MAP DATA', 330, (t - 6) / 10, { x: 270, size: 72 }); type('IN THE GAME', 330, (t - 14) / 10, { x: 810, size: 72 }); small('OPENSTREETMAP', 392, (t - 10) / 10, { x: 270, size: 28, color: CREAM });
    } else {
      const u = (t - half) / half, x = mix(540, 60, both((u - .12) * 1.2)); data(o, k, TOP.e, TOP.n, 0, 0, W, H); g.save(); g.beginPath(); g.rect(x, 0, W - x, H); g.clip(); await shot('o_top', t, 0, 0, W, H); g.restore();
      g.fillStyle = CREAM; g.shadowColor = '#000'; g.shadowBlur = 20; g.fillRect(x - 3, 0, 6, H); g.beginPath(); g.arc(x, 1120, 30, 0, 7); g.fill(); g.shadowBlur = 0;
      shade(0, 520, .85, 0); type('Same place. Same scale.', 330, (t - half - 4) / 10, { size: 100 }); small('SEMANGGI, JAKARTA', 400, (t - half - 14) / 10, { color: CREAM });
    }
    return;
  }
  if (n < T.co) {
    const t = n - T.hi, tilt = both((t - 34) / 62), low = both((t - 92) / 16); g.fillStyle = INK; g.fillRect(0, 0, W, H);
    if (low < 1) { g.save(); g.globalAlpha = 1; hills(mix(Math.PI / 2, .13, tilt), mix(.12, -.42, both(t / 108)), mix(.17, .27, tilt), mix(1010, 1190, tilt), both((t - 26) / 26), t / 40, 700); g.restore(); shade(0, 560, .9, 0); }
    if (low > 0) { g.fillStyle = `rgba(14,22,34,${low})`; g.fillRect(0, 0, W, H); }
    type('Real heights.', 330, (t - 4) / 12); small('30 M GRID FROM COPERNICUS SATELLITES', 400, (t - 14) / 12, { alpha: 1 - low });
    if (low > 0) {
      const q = clips.o_naik && clips.o_naik.csv, i = t - 100, r = q && q[clamp(Math.round(i), 0, q.length - 1)];
      chart(60, 470, 960, 400, (t - 98) / 44, r && t > 146 ? along(r) : null, low);
      g.save(); g.globalAlpha = low; g.font = '28px IN'; g.textAlign = 'left'; g.fillStyle = GOLD; g.fillText('Road in the game', 60, 418); g.fillStyle = '#7ff0e6'; g.fillText('Satellite data', 330, 418); g.restore();
      const s = ease((t - 98) / 14); await footage('o_naik', i, 0, 960 + (1 - s) * 960, W, 960); shade(960, 200, .5 * s, 0);
      small('MEDIAN DIFFERENCE 0.8 M, OVER 16.9 KM', 935, (t - 140) / 10, { size: 30, color: CREAM, space: 3 }); type(r ? `${Math.round(r[3])} m` : '', 1110, (t - 108) / 8, { size: 110, x: 60, align: 'left' }); small('SITINJAU LAUIK, WEST SUMATRA', 1160, (t - 112) / 10, { x: 62, align: 'left', size: 28, color: CREAM });
    }
    return;
  }
  if (n < T.my) {   // two collages of three
    const two = n >= T.c2, t = n - (two ? T.c2 : T.co);
    await rows(two ? [['o_bensin', 0], ['o_musala', 12], ['o_hujan', 24]] : [['o_hutan', 0, 62], ['o_feri', 12, 14], ['o_kota', 24]], t);
    const words = two ? ['Fill up.', 'A place to pray.', 'Every weather.'] : ['Rainforest.', 'The ferry.', 'Jakarta.'];
    words.forEach((w, i) => type(w, 590 + 640 * i, (t - 8 - 12 * i) / 12, { size: 88, x: 60, align: 'left' }));
    return;
  }
  if (n < T.en) {
    const t = n - T.my, cars = [['gt', 0, 'Midnight touge'], ['rs', 37, 'Matte black'], ['jip', 62, 'Explorer'], ['bak', 87, 'Truck art']], [clip, from, name] = cars.filter(c => t >= c[1]).pop();
    await footage(clip, t - from, 0, 0, W, H); shade(0, 620, .55, 0); shade(1300, 620, 0, .7);
    type('Make it yours.', 330, (t - 3) / 12); small(name.toUpperCase(), 1560, (t - from + 4) / 8, { size: 36, color: CREAM });
    black(both((t - 113) / 12)); return;
  }
  const t = n - T.en, out = both((t - 108) / 22); g.save(); g.globalAlpha = both(t / 14) * (1 - out); const s = 1 + t * .0004; g.translate(W / 2, 900); g.scale(s, s); g.drawImage(title, -450, -75, 900, 900 * title.height / title.width); g.restore();
  type('Music: “Soliloquy” by Matthew Pablo, CC BY 3.0, shortened. “The Hope” by TAD.\nIn-game footage. Map data © OpenStreetMap contributors.\nElevation: Copernicus WorldDEM-30 © DLR e.V. 2010-2014\nand © Airbus Defence and Space GmbH 2014-2018,\nprovided under COPERNICUS by the European Union and ESA.', 1560, (t - 16) / 14, { size: 25, font: 'IN', color: '#8fa0b5', alpha: 1 - out });
}

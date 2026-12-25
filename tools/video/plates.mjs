// Invented dinners for the video and pictures of them, drawn here: nobody's recipes and
// nobody's photos.

/** Numbers that look random and are the same every time. */
function dice(seed) {
  let state = seed * 7919 + 17;
  return (from, to) => {
    state = (state * 48271) % 2147483647;
    return from + (state / 2147483647) * (to - from);
  };
}

const many = (count, draw) => Array.from({ length: count }, (_, index) => draw(index)).join('');
/** A place on the plate at most `spread` from its middle. */
const near = (roll, x, y, spread) => {
  const [angle, far] = [roll(0, Math.PI * 2), Math.sqrt(roll(0, 1)) * spread];
  return [x + Math.cos(angle) * far, y + Math.sin(angle) * far];
};
/** An uneven round shape. */
function blob(roll, x, y, radius, uneven = 0.12) {
  const points = many(12, (index) => {
    const angle = (index / 12) * Math.PI * 2;
    const far = radius * roll(1 - uneven, 1 + uneven);
    return `${x + Math.cos(angle) * far},${y + Math.sin(angle) * far} `;
  }).trim().split(' ').map((point) => point.split(',').map(Number));
  const middle = (a, b) => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  const start = middle(points.at(-1), points[0]);
  return `M${start} ${points.map((point, index) => `Q${point} ${middle(point, points[(index + 1) % 12])}`).join(' ')}Z`;
}
const shade = 'filter="url(#lift)"';

const food = {
  sauce: (roll, { x = 600, y = 450, r = 250, color, light }) => `<path d="${blob(roll, x, y, r)}" fill="${color}" ${shade}/>
    <path d="${blob(roll, x - r * 0.12, y - r * 0.15, r * 0.7, 0.2)}" fill="${light}" opacity=".55"/>`,
  soup: (roll, { color, light }) => `<circle cx="600" cy="450" r="292" fill="${color}"/>
    <path d="M430 400 C520 300 640 520 780 400" stroke="${light}" stroke-width="26" stroke-linecap="round" fill="none" opacity=".85"/>
    <path d="M450 530 C560 440 660 610 760 520" stroke="${light}" stroke-width="18" stroke-linecap="round" fill="none" opacity=".7"/>`,
  rice: (roll, { x, y, r = 150, color = '#fbf6e6' }) => `<path d="${blob(roll, x, y, r)}" fill="${color}" ${shade}/>${many(130, () => {
    const [a, b] = near(roll, x, y, r * 0.92);
    return `<ellipse cx="${a}" cy="${b}" rx="13" ry="5" fill="${roll(0, 1) > 0.5 ? '#fffdf4' : '#e9dfc4'}" transform="rotate(${roll(0, 180)} ${a} ${b})"/>`;
  })}`,
  pasta: (roll, { color = '#f0cf7a', dark = '#d9ae4e' }) => many(70, (index) => {
    const [[a, b], [c, d], [e, f]] = [near(roll, 600, 450, 245), near(roll, 600, 450, 250), near(roll, 600, 450, 245)];
    return `<path d="M${a} ${b} Q${c} ${d} ${e} ${f}" stroke="${index % 3 ? color : dark}" stroke-width="15" stroke-linecap="round" fill="none"/>`;
  }),
  pieces: (roll, { x = 600, y = 450, spread = 170, count = 9, size = 48, color, light }) => many(count, () => {
    const [a, b] = near(roll, x, y, spread);
    return `<path d="${blob(roll, a, b, size, 0.2)}" fill="${color}" ${shade}/><path d="${blob(roll, a - size * 0.2, b - size * 0.25, size * 0.45, 0.25)}" fill="${light}" opacity=".7"/>`;
  }),
  slices: (roll, { x, y, count = 4, step = [38, 78], r = 78, color = '#f6e9c8' }) => many(count, (index) => {
    const [a, b] = [x + index * step[0], y + index * step[1]];
    return `<ellipse cx="${a}" cy="${b}" rx="${r}" ry="${r * 0.8}" fill="${color}" ${shade}/>${many(9, () => {
      const [c, d] = near(roll, a, b, r * 0.6);
      return `<circle cx="${c}" cy="${d}" r="${roll(2, 6)}" fill="#dcc797"/>`;
    })}`;
  }),
  greens: (roll, { x = 600, y = 450, spread = 200, count = 26, color = '#4d8a3a' }) => many(count, () => {
    const [a, b] = near(roll, x, y, spread);
    return `<ellipse cx="${a}" cy="${b}" rx="${roll(9, 17)}" ry="${roll(5, 8)}" fill="${color}" transform="rotate(${roll(0, 180)} ${a} ${b})"/>`;
  }),
  peas: (roll, { count = 40, spread = 210, color = '#6fae3f', x = 600, y = 450, size = 13 }) => many(count, () => {
    const [a, b] = near(roll, x, y, spread);
    return `<circle cx="${a}" cy="${b}" r="${size}" fill="${color}"/><circle cx="${a - size / 3}" cy="${b - size / 3}" r="${size / 3}" fill="#fff" opacity=".4"/>`;
  }),
  fillet: (roll, { color = '#ee8a5c', light = '#f9b792' }) => `<g transform="rotate(-18 560 400)"><rect x="370" y="310" width="380" height="180" rx="80" fill="${color}" ${shade}/>
    ${many(6, (index) => `<path d="M${430 + index * 50} 330 q26 70 0 140" stroke="${light}" stroke-width="9" fill="none"/>`)}</g>`,
  egg: (roll, { x, y }) => `<path d="${blob(roll, x, y, 88, 0.12)}" fill="#fffdf6" ${shade}/><circle cx="${x}" cy="${y}" r="36" fill="#f3ae22"/>`,
  pizza: (roll) => `<circle cx="600" cy="450" r="300" fill="#d59a4d" ${shade}/><circle cx="600" cy="450" r="262" fill="#c8402a"/>
    ${many(26, () => { const [a, b] = near(roll, 600, 450, 215); return `<path d="${blob(roll, a, b, 40, 0.25)}" fill="#f8e3a4"/>`; })}
    ${many(9, () => { const [a, b] = near(roll, 600, 450, 200); return `<circle cx="${a}" cy="${b}" r="32" fill="#a92f22"/><circle cx="${a - 8}" cy="${b - 8}" r="12" fill="#cf5a45"/>`; })}`,
  rolls: (roll, { color = '#eac27e', fill = '#fff4dc' }) => many(3, (index) => `<g transform="rotate(${-24 + index * 4} 600 ${330 + index * 120})">
    <rect x="370" y="${285 + index * 120}" width="460" height="104" rx="52" fill="${color}" ${shade}/><ellipse cx="822" cy="${337 + index * 120}" rx="24" ry="46" fill="${fill}"/>
    ${many(7, () => `<circle cx="${roll(410, 780)}" cy="${roll(305, 370) + index * 120}" r="${roll(7, 15)}" fill="#c98d43" opacity=".55"/>`)}</g>`),
};

export function plate({ look, cloth }, seed) {
  const roll = dice(seed + 1);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="900" viewBox="0 0 1200 900">
    <defs><filter id="lift" x="-30%" y="-30%" width="160%" height="160%"><feDropShadow dx="0" dy="8" stdDeviation="8" flood-color="#2a1705" flood-opacity=".35"/></filter>
    <radialGradient id="dish"><stop offset=".72" stop-color="#fdfdfb"/><stop offset=".78" stop-color="#e6e9ee"/><stop offset=".84" stop-color="#fff"/></radialGradient></defs>
    <rect width="1200" height="900" fill="${cloth}"/>
    ${many(9, (index) => `<rect x="${index * 150 - 20}" width="34" height="900" fill="#fff" opacity=".13"/><rect y="${index * 150 - 60}" width="1200" height="34" fill="#fff" opacity=".13"/>`)}
    <circle cx="600" cy="450" r="395" fill="url(#dish)" ${shade}/><circle cx="600" cy="450" r="386" fill="none" stroke="#1f449c" stroke-width="11"/>
    ${look.map(([kind, how = {}]) => food[kind](roll, how)).join('')}</svg>`;
}

const [BROWN, GREEN, YELLOW, BLUE, ROSE] = ['#a9764a', '#6f8f72', '#d7a94b', '#6c86ad', '#b86f63'];
const potatoes = { color: '#f0d27c', light: '#fbe9ad' };
const chicken = { color: '#d99a52', light: '#f0c383' };
const beef = { color: '#6d3a22', light: '#96573a' };

const meal = (name, minutes, cloth, look, ingredients, steps) => ({ name, minutes, cloth, look, ingredients, steps });

export const MEALS = [
  meal('Kuřecí kari s rýží', 40, GREEN,
    [['sauce', { x: 690, y: 480, r: 200, color: '#dd9a26', light: '#f3bf55' }], ['pieces', { x: 700, y: 480, spread: 130, count: 8, ...chicken }], ['rice', { x: 455, y: 410 }], ['greens', { x: 690, y: 470, spread: 150, count: 18 }]],
    ['600 g kuřecí prsa', '1 cibule', '400 ml kokosové mléko', '2 lžíce kari pasta', '300 g rýže', 'olej', 'sůl'],
    ['Rýži dejte vařit.', 'Cibuli zpěňte na oleji a přidejte kari pastu.', 'Vložte kuřecí prsa na kousky, zalijte kokosovým mlékem a vařte 20 minut.', 'Podávejte s rýží.']),
  meal('Boloňské špagety', 45, ROSE,
    [['pasta'], ['sauce', { r: 150, color: '#a8371f', light: '#cf5c38' }], ['pieces', { spread: 110, count: 16, size: 20, ...beef }], ['greens', { spread: 120, count: 14 }]],
    ['500 g mleté hovězí maso', '1 cibule', '2 mrkve', '400 g rajčatové pyré', '400 g špagety', 'sůl'],
    ['Cibuli a mrkev nakrájejte nadrobno a osmahněte.', 'Přidejte mleté maso, opečte ho a zalijte rajčatovým pyré.', 'Vařte 30 minut a mezitím uvařte špagety.']),
  meal('Hovězí guláš s knedlíkem', 120, BLUE,
    [['sauce', { x: 670, y: 460, r: 215, color: '#8f3a1c', light: '#b9592f' }], ['pieces', { x: 690, y: 450, spread: 140, count: 9, ...beef }], ['slices', { x: 390, y: 330 }], ['greens', { x: 690, y: 450, spread: 130, count: 10 }]],
    ['800 g hovězí kližka', '3 cibule', '3 lžíce sladká paprika', '1 houskový knedlík', 'sůl'],
    ['Cibuli osmahněte dozlatova.', 'Přidejte hovězí kližku na kostky a papriku, zalijte vodou.', 'Duste 90 minut doměkka.', 'Podávejte s knedlíkem.']),
  meal('Pečený losos s bramborem', 35, YELLOW,
    [['pieces', { x: 700, y: 580, spread: 130, count: 9, ...potatoes }], ['fillet'], ['greens', { x: 650, y: 520, spread: 210, count: 24 }]],
    ['600 g losos', '800 g brambory', '1 citron', 'máslo', 'sůl'],
    ['Brambory uvařte doměkka.', 'Lososa osolte, pokapejte citronem a pečte 15 minut.', 'Brambory promíchejte s máslem a podávejte.']),
  meal('Domácí pizza', 60, GREEN, [['pizza'], ['greens', { spread: 200, count: 12 }]],
    ['500 g hladká mouka', '1 kostka droždí', '200 g rajčatové pyré', '250 g mozzarella', '100 g šunka', 'sůl'],
    ['Z mouky, droždí a vody zadělejte těsto a nechte ho 30 minut kynout.', 'Rozválejte ho a potřete rajčatovým pyré.', 'Přidejte mozzarellu a šunku a pečte 12 minut.']),
  meal('Rizoto s hráškem', 35, BROWN, [['rice', { x: 600, y: 450, r: 250, color: '#f3e6b8' }], ['peas'], ['greens', { count: 10 }]],
    ['300 g rýže', '250 g mražený hrášek', '1 cibule', '80 g parmazán', '700 ml zeleninový vývar', 'máslo'],
    ['Cibuli zpěňte na másle a přisypte rýži.', 'Postupně přilévejte vývar a vařte 20 minut.', 'Vmíchejte hrášek a parmazán.']),
  meal('Palačinky s tvarohem', 30, ROSE, [['rolls'], ['peas', { count: 16, spread: 240, color: '#b0243f', size: 17 }]],
    ['500 ml mléko', '2 vejce', '250 g hladká mouka', '250 g tvaroh', '100 g jahodová marmeláda'],
    ['Mléko, vejce a mouku rozmíchejte na těsto.', 'Smažte tenké palačinky.', 'Naplňte je tvarohem a marmeládou.']),
  meal('Čočka s vejcem', 40, YELLOW, [['sauce', { r: 245, color: '#7c5a2c', light: '#9b7740' }], ['peas', { count: 120, spread: 220, color: '#8e6a35', size: 11 }], ['egg', { x: 540, y: 410 }], ['egg', { x: 700, y: 510 }], ['greens', { count: 12 }]],
    ['400 g čočka', '4 vejce', '1 cibule', '4 kyselé okurky', 'ocet', 'sůl'],
    ['Čočku vařte 30 minut doměkka.', 'Zahustěte ji a dochuťte octem.', 'Podávejte s vejcem a okurkou.']),
  meal('Tortilly s kuřecím masem', 30, BLUE, [['rolls', { color: '#ecd3a0', fill: '#7da14b' }], ['greens', { x: 760, y: 560, spread: 130, count: 22 }]],
    ['400 g kuřecí prsa', '6 tortilly', '1 ledový salát', '2 rajčata', '150 g zakysaná smetana'],
    ['Kuřecí prsa nakrájejte na nudličky a opékejte 10 minut.', 'Salát a rajčata nakrájejte.', 'Naplňte tortilly a zabalte je.']),
  meal('Těstoviny s tuňákem', 20, GREEN, [['pasta', { color: '#f3d891', dark: '#dfba68' }], ['pieces', { spread: 170, count: 13, size: 30, color: '#c49a83', light: '#e3c3b0' }], ['peas', { count: 14, spread: 200, color: '#c9372c', size: 20 }], ['greens', { count: 16 }]],
    ['400 g těstoviny', '2 konzervy tuňák', '250 g cherry rajčata', '1 cibule', 'olivový olej'],
    ['Těstoviny uvařte podle návodu.', 'Cibuli osmahněte, přidejte rajčata a vařte 8 minut.', 'Vmíchejte tuňáka a těstoviny.']),
  meal('Dýňová polévka', 40, BROWN, [['soup', { color: '#e08a24', light: '#fbe6c4' }], ['greens', { spread: 120, count: 14 }]],
    ['1 dýně hokkaidó', '1 cibule', '200 ml smetana', '800 ml zeleninový vývar', 'sůl'],
    ['Dýni a cibuli nakrájejte a opečte.', 'Zalijte vývarem a vařte 20 minut.', 'Rozmixujte se smetanou.']),
  meal('Kuře na paprice', 60, YELLOW, [['sauce', { x: 640, y: 450, r: 235, color: '#dd7a3c', light: '#f2a467' }], ['pieces', { x: 640, y: 430, spread: 120, count: 5, size: 74, ...chicken }], ['slices', { x: 400, y: 380, count: 3 }]],
    ['800 g kuřecí stehna', '2 cibule', '2 lžíce sladká paprika', '200 ml smetana', '1 houskový knedlík', 'sůl'],
    ['Cibuli zpěňte a přidejte papriku.', 'Vložte kuřecí stehna, podlijte vodou a duste 40 minut.', 'Zjemněte smetanou a podávejte s knedlíkem.']),
];

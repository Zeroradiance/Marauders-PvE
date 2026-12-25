// The launcher's screens. Every action is one `api` call into the program (src/ops.rs).
'use strict';
const invoke = (op, args) => window.__TAURI__.core.invoke('api', { op, args: args || {} });
const art = path => window.__TAURI__.core.convertFileSrc(path, 'art');
const esc = v => String(v ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const $ = (s, el = document) => el.querySelector(s);
const $$ = (s, el = document) => [...el.querySelectorAll(s)];
const BOOT = window.BOOT || {};
const OUR_ART = [['Asteroid run', 'art/asteroid-run.svg'], ['Hangar', 'art/hangar.svg'], ['Ring station', 'art/ring-station.svg']];

const main = $('main');
let tab, data, actions = {};

let toastTimer;
function toast(text, bad) {
  const t = $('#toast');
  clearTimeout(toastTimer);
  t.hidden = !text;
  t.textContent = text || '';
  t.className = bad ? 'bad' : '';
  if (text) toastTimer = setTimeout(() => { t.hidden = true; }, bad ? 12000 : 6000);
}

/** An action: says what came of it, and answers whether it worked. */
async function run(op, args, busy) {
  if (busy) toast(busy);
  try {
    const out = await invoke(op, args);
    toast(out && out.note);
    return true;
  } catch (e) {
    toast(String(e), true);
    return false;
  }
}

function confirmed(text) {
  const d = $('#ask');
  $('p', d).textContent = text;
  d.returnValue = 'no';
  d.showModal();
  return new Promise(done => d.addEventListener('close', () => done(d.returnValue === 'yes'), { once: true }));
}

const line = (title, small, right = '') => `<div class="line"><div>${title}${small ? `<small>${small}</small>` : ''}</div>${right}</div>`;
const button = (label, act, arg = '', cls = 'sm') => `<button type="button" class="${cls}" data-act="${act}" data-arg="${esc(arg)}">${label}</button>`;
const plate = (title, body) => `<div class="plate">${title ? `<h2>${title}</h2>` : ''}${body}</div>`;
const later = '<span class="tag">Not built yet</span>';
const options = (list, chosen, label = x => x) => list.map(x => `<option value="${esc(x)}"${x === chosen ? ' selected' : ''}>${esc(label(x))}</option>`).join('');

// ---------------------------------------------------------------- artwork

let pictures = OUR_ART.map(([name, url]) => ({ name, url }));
let artChoice = { rotate: true, pick: null }, shown = 0, front = 0;

function setPictures(raid) {
  pictures = [...raid.pictures.map((name, i) => ({ name, url: art('pic/' + i) })), ...OUR_ART.map(([name, url]) => ({ name, url }))];
  artChoice = { rotate: raid.art.rotate !== false, pick: raid.art.pick ?? null };
  const i = pictures.findIndex(p => p.name === artChoice.pick);
  if (i >= 0 && !artChoice.rotate) shown = i;
  shown %= pictures.length;
  document.documentElement.style.setProperty('--art', `url("${new URL(pictures[shown].url, location.href)}")`);
}

function show(i) {
  shown = (i + pictures.length) % pictures.length;
  const shots = $$('.shot');
  if (!shots.length) return;
  front ^= 1;
  shots[front].style.backgroundImage = `url("${pictures[shown].url}")`;
  shots[front].style.opacity = 1;
  shots[front ^ 1].style.opacity = 0;
}

const still = matchMedia('(prefers-reduced-motion: reduce)');
setInterval(() => { if (tab === 'raid' && artChoice.rotate && !still.matches && !document.hidden) show(shown + 1); }, 8000);

// ---------------------------------------------------------------- screens

const screens = {};
let station = 0;

screens.raid = async () => {
  const [raid, status] = await Promise.all([invoke('raid'), invoke('status')]);
  setPictures(raid);
  data = raid;
  const map = raid.maps.find(m => m.id === raid.map);
  const condition = raid.conditions.find(c => c.name === raid.condition) || raid.conditions[0];
  const forced = condition.maps.map(id => (raid.maps.find(m => m.id === id) || {}).name || id);
  const active = raid.saves.find(s => s.active);
  return `<section id="home">
  <div class="banner"><div class="shot"></div><div class="shot"></div>
    <div class="flip">${button('&#8249;', 'flip', -1, '')}${button('&#8250;', 'flip', 1, '')}</div>
    <h1>${map ? esc(map.name) : 'Random map'}</h1><p>Where you're raiding next${map ? `, a ${esc(map.kind)}` : ''}</p></div>
  <div class="chart">
    <div class="stations" role="group" aria-label="Raid map">
      ${[{ id: '', name: 'Random map' }, ...raid.maps].map(m => `<button type="button" data-act="map" data-arg="${m.id}" aria-pressed="${m.id === raid.map}">${m.name}</button>`).join('')}
    </div>
    <div class="plan"></div>
  </div>
  <aside>
    <div><label for="save">Save</label><select id="save" data-on="save">${raid.saves.length
      ? (active ? '' : '<option value="">The newest one</option>') + raid.saves.map(s => `<option value="${esc(s.id)}"${s.active ? ' selected' : ''}>${esc(s.name)}, $${s.cash.toLocaleString()}</option>`).join('')
      : '<option value="">No saves yet</option>'}</select></div>
    <div><label for="cond">Raid conditions</label><select id="cond" data-on="condition">${options(raid.conditions.map(c => c.name), condition.name)}</select>
      <p class="sub">${esc(condition.about)}${forced.length ? ` Picks the map itself: ${esc(forced.join(' or '))}.` : ''}</p></div>
    <div><h2>Crew</h2><p class="sub">Friends can join your raid: ${raid.host ? 'on' : 'off'}. Picking a crew here is not built yet.</p>${button('Co-op', 'go', 'coop')}</div>
    <div class="status"><span class="dot"></span><div id="srv"></div></div>
    <button type="button" class="play" data-act="play">Play</button>
  </aside></section>`;
};

screens.raid.after = async () => {
  show(shown);
  drawPlan();
  await poll();
};

function drawPlan() {
  const map = data.maps.find(m => m.id === data.map);
  const el = $('.plan');
  if (!map) { el.innerHTML = '<div class="pic"><div class="none">The game picks the map when the raid starts.</div></div>'; return; }
  station %= map.stations.length;
  const s = map.stations[station];
  el.innerHTML = `<div class="sub">Stations seen on this map</div>
    <div class="names">${map.stations.map((x, i) => `<button type="button" data-act="station" data-arg="${i}" aria-pressed="${i === station}">${esc(x.name)}</button>`).join('')}</div>
    <div class="pic">${s.plan ? `<img src="${art('map/' + s.plan)}" alt="Deck plan: ${esc(s.name)}">` : '<div class="none">No deck plan drawn yet.</div>'}</div>`;
}

screens.saves = async () => {
  data = await invoke('saves');
  const rows = data.map(s => `<div class="line" data-save="${esc(s.id)}"><div>${esc(s.name)} ${s.active ? '<span class="warn">in play</span>' : ''} ${s.damaged ? '<span class="bad">damaged</span>' : ''}
      <small>$${s.cash.toLocaleString()} &middot; ${s.xp} xp &middot; ${s.items} items &middot; ${s.rows} stash rows &middot; last played ${esc(s.played)}</small></div>
      ${s.active ? '' : button('Use', 'save_use', s.id)} ${s.can_undo ? button('Undo raid', 'save_undo', s.id) : ''}
      ${button('Rename', 'save_rename_open', s.id)} ${button('Copy', 'save_copy', s.id)} ${button('Export', 'save_export', s.id)} ${button('Delete', 'save_delete', s.id)}</div>`).join('');
  return `<section class="page"><h1>Saves</h1>
  ${plate('Your saves', (rows || '<p class="sub">No saves yet. Play once and the first one lands here, or make one below.</p>') + '<p class="sub">Play uses the save marked in play; closing the game puts its state back.</p>')}
  ${plate('New save', `<form data-form="save_new">
    <div class="fields"><div><label>Name</label><input name="name" placeholder="Weekend raider"></div>
    <div><label>Stash rows (15 is normal, 25 the most)</label><input name="rows" type="number" min="10" max="25" value="15"></div></div>
    <label class="check"><input type="checkbox" name="gear"> Starting gear: top guns, ammo and armour in the stash</label>
    <label class="check"><input type="checkbox" name="money"> Infinite money</label>
    <div class="btns"><button class="sm go">Create</button></div></form>`)}
  ${plate('Import', `<p class="sub">A backup zip, one save folder, or an older install's folder. Nothing at the source is changed.</p>
    <form data-form="save_import"><input name="path" placeholder="/path/to/backup.zip or folder" aria-label="Path to import"><div class="btns"><button class="sm">Import</button></div></form>`)}
  </section>`;
};

screens.server = async () => {
  const [s, status] = await Promise.all([invoke('server'), invoke('status')]);
  data = s;
  const choice = (mode, title, text) => `<label class="choice"><input type="radio" name="mode" value="${mode}"${s.mode === mode ? ' checked' : ''}><b>${title}</b><span>${text}</span></label>`;
  return `<section class="page"><h1>Where's your server?</h1>
  <form data-form="server_save">
    ${choice('local', 'On this PC', 'Your saves stay here.')}
    ${choice('friend', "A friend's PC", 'Point the game at their address. Your saves stay here.')}
    ${choice('own', 'A server of your own', 'A home server or rented machine. Your saves live there.')}
    <div class="fields" style="margin-top:14px"><div><label>Server address (for the last two)</label><input name="address" placeholder="192.168.1.20:7350" value="${s.mode === 'local' ? '' : esc(s.address)}"></div></div>
    <div class="fields"><div><label>Server port</label><input name="socket" type="number" value="${s.socket}"></div>
      <div><label>Dashboard port</label><input name="console" type="number" value="${s.console}"></div>
      <div><label>Connection helper port</label><input name="punch" type="number" value="${s.punch}"></div></div>
    <div class="btns"><button class="sm go">Save</button>${button('Test connection', 'test', '', 'act')}</div>
  </form>
  ${plate('Connection', `
    ${line('Pointed at', esc(s.address), `<span class="${status.up ? 'ok' : 'sub'}" id="conn">${status.up ? 'Answering' : 'Nothing answering'}</span>`)}
    ${line('Server on this PC', s.pid ? `Started from here, process ${s.pid}` : 'Not started from here', button('Start', 'server_start') + button('Stop', 'server_stop'))}
    ${line('Server dashboard', 'Players, saves and logs in your browser. Admin sign-in needs MARAUDERS_CONSOLE_PASSWORD set where the server is started.', button('Open dashboard', 'dashboard', '', 'act'))}
    ${line('Server log', 'backend/server.log, for a server started from here', button('Open', 'open_log', 'server'))}`)}
  </section>`;
};

screens.account = async () => {
  const a = await invoke('account');
  data = a;
  if (a.note) toast(a.note, true);
  const field = (name, label, type = 'text', value = '') => `<div><label>${label}</label><input name="${name}" type="${type}" value="${esc(value)}" autocomplete="off"></div>`;
  let body;
  if (!a.signed) {
    body = plate('Sign in', `<form data-form="sign">
      <div class="fields">${field('server', 'Server address, like 192.168.1.20:7350', 'text', a.server || '')}</div>
      <div class="fields">${field('name', 'Name')}${field('password', 'Password (8 characters or more)', 'password')}</div>
      <div class="btns"><button class="sm go" value="sign_in">Sign in</button><button class="sm" value="sign_up">Create account</button></div></form>`);
  } else {
    const reset = a.signed.must_change;
    body = plate('Signed in', line(esc(a.signed.username), `Player ${a.signed.number}, on ${esc(a.server)}`, button('Sign out', 'sign_out')))
      + plate(reset ? 'Pick a new password' : 'Change password', `${reset ? '<p class="warn">Your password was reset. Pick a new one to play signed in.</p>' : ''}
      <form data-form="password"><div class="fields">${field('old', 'Current (or temporary) password', 'password')}${field('new', 'New password', 'password')}${field('again', 'New password again', 'password')}</div>
      <div class="btns"><button class="sm go">Save password</button></div></form>`);
  }
  return `<section class="page"><h1>Account</h1><p class="sub">Your account on a Marauders PvE server. Friends find you by this name.</p>${body}</section>`;
};

screens.coop = async () => {
  const c = await invoke('coop');
  return `<section class="page"><h1>Co-op</h1>
  ${plate('Host your raids', `<label class="check"><input type="checkbox" data-on="host"${c.host ? ' checked' : ''}> Friends can join my raids (UDP 7777, once you're in the raid)</label>
    <p class="sub">Each player plays from their own save; nothing of the stash is shared. Network setup: docs/COOP.md.</p>
    <p>${c.addresses.length ? 'Your addresses: ' + esc(c.addresses.join(', ')) : 'No network address found.'}</p>`)}
  ${plate("Join a friend's raid", `<form data-form="coop_join"><label>Their address</label><input name="address" value="${esc(c.last)}" placeholder="192.168.1.20 or 10.147.17.5:7777"><div class="btns"><button class="sm go">Join</button></div></form>
    <p class="sub">The save you picked plays; the game connects from its menu.</p>`)}
  ${plate('Second copy on this PC (co-op test)', `<p class="sub">Another player with its own save and backend, which joins your raid once its menu is up. Start your raid first, with hosting on.</p>
    <form data-form="second_copy"><div class="fields"><div><label>Host address</label><input name="address" value="${esc(c.last || '127.0.0.1')}"></div><div><label>Player number</label><input name="player" type="number" min="2" max="9" value="2"></div></div>
    <div class="btns"><button class="sm">Start second copy</button></div></form>`)}
  </section>`;
};

screens.files = async () => {
  const f = await invoke('files');
  data = f;
  return `<section class="page"><h1>Game files</h1>
  ${plate('', line('Your Steam copy', f.steam ? esc(f.steam) + '. Only read, never changed.' : 'Install Marauders in Steam, or set config/game_path.txt.', `<span class="${f.steam ? 'ok' : 'bad'}">${f.steam ? 'Found' : 'Not found'}</span>`)
    + line('Game build', f.build ? esc(f.build) : 'Unknown')
    + line('Launcher copy', f.built ? esc(f.copy) : 'Made on the first Play: large files are linked, changed files are real copies.', button(f.built ? 'Rebuild copy' : 'Build copy', 'rebuild_copy'))
    + line('Ownership check', 'Asking Steam whether this account owns the game', later)
    + line('Check file hashes', '', later)
    + line('Your player ID', f.player ? esc(f.player) : 'Made on the first start', f.player ? button('Copy ID', 'copy_id') : ''))}
  ${plate('Updates', `<p class="sub">Version ${esc(f.version)}. The check reads the public releases; it carries nothing about you.</p>
    <div class="btns">${button('Check for updates', 'update_check')}${button('Install latest', 'update_install')}</div>`)}
  ${plate('Report a problem', `<p class="sub">One zip on your Desktop with the logs, the newest crash report and the build number, stripped of what identifies you.</p>
    <div class="btns">${button('Build report zip', 'report')}</div>`)}
  </section>`;
};

screens.linux = async () => {
  const l = await invoke('linux');
  data = l;
  l.vars = []; l.comments = [];
  for (const raw of l.env.split('\n')) {
    const t = raw.trim();
    if (!t) continue;
    if (t.startsWith('#') || !t.includes('=')) l.comments.push(raw);
    else l.vars.push([t.slice(0, t.indexOf('=')).trim(), t.slice(t.indexOf('=') + 1).trim()]);
  }
  l.vars = l.vars.filter(v => v[0] !== 'PROTON_DISABLE_LSTEAMCLIENT');
  return `<section class="page"><h1>Linux</h1>
  ${plate('Proton', (l.protons.length ? l.protons.map(p => line(esc(p.name), esc(p.path), p.chosen ? '<span class="ok">In use</span>' : button('Use', 'proton', p.path))).join('')
      : '<p class="bad">No Proton builds found in Steam\'s folders.</p>') + line('Download or remove Proton builds', '', later))}
  ${plate('Performance and display', line('MangoHud, GameMode and Wayland switches', 'Until then, set the variables below, such as MANGOHUD=1.', later))}
  ${plate('Environment variables', `<div class="env"><input value="PROTON_DISABLE_LSTEAMCLIENT" disabled aria-label="Name"><input value="1" disabled aria-label="Value"><span class="sub">Required</span></div>
    <div id="vars"></div>${button('Add variable', 'var_add')}`)}
  <div><label for="args">Launch arguments</label><input id="args" value="${esc(l.args)}" placeholder="-windowed"></div>
  <div><label for="pfx">Wine prefix folder (empty: the launcher's own)</label><input id="pfx" value="${esc(l.prefix)}"></div>
  <div class="btns">${button('Save Linux settings', 'linux_save', '', 'sm go')}${button('Save and play', 'linux_play', '', 'act')}</div>
  </section>`;
};
screens.linux.after = () => drawVars();

function drawVars() {
  $('#vars').innerHTML = data.vars.map((v, i) => `<div class="env"><input data-var="${i}" data-at="0" value="${esc(v[0])}" aria-label="Name" placeholder="NAME"><input data-var="${i}" data-at="1" value="${esc(v[1])}" aria-label="Value" placeholder="value">${button('Remove', 'var_remove', i)}</div>`).join('');
}
const readVars = () => $$('[data-var]').forEach(i => { data.vars[i.dataset.var][i.dataset.at] = i.value; });

async function saveLinux() {
  readVars();
  const lines = [...data.comments, ...data.vars.filter(v => v[0] || v[1]).map(v => `${v[0].trim()}=${v[1]}`)];
  return run('linux_save', { proton: data.proton, prefix: $('#pfx').value, args: $('#args').value, env: lines.map(l => l + '\n').join('') });
}

screens.mods = async () => {
  const m = await invoke('mods');
  data = m;
  const names = ['shift', 'ctrl', 'alt', 'tab', 'backslash', 'space', 'enter', ...Array.from({ length: 12 }, (_, i) => 'f' + (i + 1)), ...'abcdefghijklmnopqrstuvwxyz0123456789'];
  const key = (name, label, i) => `<div><label>${label}</label><select name="${name}">${options(names, m.keys[i])}</select></div>`;
  return `<section class="page"><h1>Mods</h1>
  ${plate('No player mods yet', '<p class="sub">Mod support has not been designed. This is where it will go.</p>')}
  ${plate('Developer tools', '<p class="sub">Diagnostic leftovers. Keep them off unless you are using them: a couple are heavy in raids.</p>'
    + m.mods.map(x => line(esc(x.name), esc(x.about), `<input type="checkbox" data-on="mod" data-arg="${esc(x.name)}" aria-label="${esc(x.name)}"${x.on ? ' checked' : ''}>`)).join(''))}
  ${plate('Overlay keys', `<p class="sub">Show or hide the in-game overlay. The UE4SS window itself still opens with Ctrl+O.</p>
    <form data-form="keys_set"><div class="fields">${key('modifier', 'Combination', 0)}${key('key', 'plus', 1)}${key('backup', 'Backup key', 2)}</div><div class="btns"><button class="sm">Save keys</button></div></form>`)}
  ${plate('Logs', line('Last game log (UE4SS)', 'Saved when the game closes', button('Open', 'open_log', 'game'))
    + line('Native control-plane log', "In the game's Binaries folder", button('Open', 'open_log', 'native'))
    + line('Launch log', 'What the launcher did on the last Play', button('Open', 'open_log', 'launch')))}
  </section>`;
};

let pveTab = 0;
screens.settings = async () => {
  const [s, raid] = await Promise.all([invoke('settings'), invoke('raid')]);
  setPictures(raid);
  data = s;
  pveTab = Math.min(pveTab, Math.max(0, s.tabs.length - 1));
  const minutes = v => /^\d+$/.test(v) ? v + ' minutes' : ({ default: "The game's own", instant: 'Instant', none: 'No limit' }[v] || v);
  const select = (name, list, chosen, label) => `<select data-on="option" data-arg="${name}">${options(list, chosen, label)}</select>`;
  const row = (title, small, control) => `<div class="row"><div>${title}<small>${small}</small></div>${control}</div>`;
  return `<section class="page"><h1>Settings</h1>
  ${plate('Artwork', `<label class="check"><input type="checkbox" data-on="rotate"${artChoice.rotate ? ' checked' : ''}> Change the Raid picture every few seconds</label>
    <p class="sub">Pictures Steam has saved on this PC, your own from config/artwork, and ours.</p>
    <div class="thumbs" role="group" aria-label="Pictures">${pictures.map((p, i) => `<button type="button" data-act="pick" data-arg="${i}" title="${esc(p.name)}" aria-label="${esc(p.name)}" aria-pressed="${i === shown}" style="background-image:url(&quot;${esc(p.url)}&quot;)"></button>`).join('')}</div>`)}
  ${plate('Window', `<label class="check"><input type="checkbox" data-on="frame"${s.frame ? ' checked' : ''}> Show the system title bar</label>`)}
  ${plate('Raid', row('Raid length', "The game's own is 25 minutes", select('length', s.lengths, s.length, minutes))
    + row('Space gate', 'When it arrives in a raid', select('gate', s.gates, s.gate, minutes))
    + row('Women among other characters', 'Percent', `<div class="val"><input type="range" min="0" max="100" value="${s.female}" data-on="option" data-arg="female" aria-label="Women among other characters"><output>${s.female}%</output></div>`)
    + row('Skip the intro splash', '', `<input type="checkbox" data-on="option" data-arg="skip" aria-label="Skip the intro splash"${s.skip ? ' checked' : ''}>`)
    + row('Start a raid by itself, once', 'Fires at the splash on the next start', button('Arm auto-raid', 'auto_raid')))}
  ${plate('Bots and PvE', s.tabs.length ? `<p class="sub">The same settings as the lobby's F10 menu. <span id="changed">${s.changed}</span> changed from the game's defaults.</p>
    <div class="row"><div>Section</div><select data-on="pvetab" aria-label="Section">${s.tabs.map((t, i) => `<option value="${i}"${i === pveTab ? ' selected' : ''}>${esc(t.name)}</option>`).join('')}</select></div><div id="rows"></div>`
    : '<p class="sub">No settings list yet: it appears after the game has run once with the mod.</p>')}
  ${plate('Presets', `${s.ai_presets.length ? `<div class="row"><div>Difficulty<small>Replaces the changed settings with the preset's</small></div><div class="val"><select id="ai" aria-label="Difficulty preset">${options(s.ai_presets)}</select>${button('Apply', 'preset_apply')}</div></div>` : ''}
    ${s.presets.length ? `<div class="row"><div>Your presets</div><div class="val"><select id="mine" aria-label="Your preset">${options(s.presets)}</select>${button('Load', 'preset_load')}</div></div>` : ''}
    <form data-form="preset_save"><div class="row"><div>Save the settings as they are<small>Under a name of yours</small></div><div class="val"><input name="name" placeholder="Name" aria-label="Preset name"><button class="sm">Save</button></div></div></form>`)}
  ${plate('Graphics and hosting', row('Upscaler', 'DLSS needs an NVIDIA RTX card', later) + row('Render scale', '', later) + row('Where bots are worked out', 'A separate game host would take load off your PC', later))}
  ${plate('About', `<p>Marauders PvE launcher</p><p class="sub">A self-hosted, offline-capable PvE build of Marauders: one launcher, one Rust backend, bots and raids on your own machine. What you change here are the files the game and its mod read.</p>
    <p class="sub">Source: github.com/Zeroradiance/Marauders-PvE</p>`)}
  </section>`;
};
screens.settings.after = () => drawRows();

function drawRows() {
  const el = $('#rows');
  if (!el) return;
  el.innerHTML = data.tabs[pveTab].rows.map(r => `<div class="row"><div>${esc(r.label)} ${Math.abs(r.value - r.default) > 1e-9 ? '<span class="warn">changed</span>' : ''}<small>${esc(r.help || r.id)}</small></div>
    <div class="val"><input type="range" min="${r.min}" max="${r.max}" step="${r.step > 0 ? r.step : 'any'}" value="${r.value}" data-on="pve" data-arg="${esc(r.id)}" aria-label="${esc(r.label)}"><output>${+r.value.toFixed(3)}</output></div></div>`).join('');
}

// ---------------------------------------------------------------- doing

const reload = () => open(tab, true);
const then = (op, argsOf) => async arg => { if (await run(op, argsOf ? argsOf(arg) : {})) await reload(); };

actions = {
  go: name => open(name),
  flip: step => show(shown + +step),
  map: then('map_set', id => ({ id })),
  station: i => { station = +i; drawPlan(); },
  play: async () => { await run('play', {}, 'Starting the launcher…'); await poll(); },
  save_use: then('save_use', id => ({ id })),
  save_copy: then('save_copy', id => ({ id })),
  save_export: then('save_export', id => ({ id })),
  save_undo: async id => { if (await confirmed('Put this save back to how it was when the last raid started?') && await run('save_undo', { id })) await reload(); },
  save_delete: async id => { if (await confirmed('Delete this save for good?') && await run('save_delete', { id })) await reload(); },
  save_rename_open: id => {
    const row = $$('[data-save]').find(r => r.dataset.save === id);
    if ($('form', row)) return;
    const s = data.find(x => x.id === id);
    row.insertAdjacentHTML('beforeend', `<form data-form="save_rename" data-id="${esc(id)}" class="btns" style="width:100%"><input name="name" value="${esc(s.name)}" aria-label="New name" style="flex:1;width:auto"><button class="sm go">Save name</button></form>`);
    $('input', row.lastElementChild).focus();
  },
  test: async () => {
    const f = $('[data-form=server_save]');
    const address = f.mode.value === 'local' ? `127.0.0.1:${f.socket.value}` : f.address.value.trim();
    toast('Testing…');
    try { const r = await invoke('server_test', { address }); toast(`${r.address} answers, ${r.ms} ms.`); }
    catch (e) { toast(String(e), true); }
  },
  server_start: async () => { if (await run('server_start')) setTimeout(reload, 1500); },
  server_stop: then('server_stop'),
  dashboard: () => run('dashboard'),
  open_log: which => run('open_log', { which }),
  sign_out: then('sign_out'),
  rebuild_copy: async () => { if (await run('rebuild_copy', {}, 'Checking the game copy. The first time takes a while…')) await reload(); },
  copy_id: async () => { await navigator.clipboard.writeText(data.player); toast('Copied.'); },
  update_check: () => run('update_check', {}, 'Checking…'),
  update_install: async () => { if (await confirmed('Download the newest release and install it over this one?')) await run('update_install', {}, 'Installing. Big parts take a while…'); },
  report: () => run('report', {}, 'Gathering…'),
  proton: path => { data.proton = path; readVars(); saveLinux().then(ok => ok && reload()); },
  var_add: () => { readVars(); data.vars.push(['', '']); drawVars(); },
  var_remove: i => { readVars(); data.vars.splice(+i, 1); drawVars(); },
  linux_save: saveLinux,
  linux_play: async () => { if (await saveLinux()) await run('play'); },
  pick: async i => {
    shown = +i;
    artChoice = { rotate: false, pick: pictures[shown].name };
    if (await run('art_set', artChoice)) await reload();
  },
  auto_raid: () => run('option_set', { name: 'auto_raid' }),
  preset_apply: then('preset_apply', () => ({ name: $('#ai').value })),
  preset_load: then('preset_load', () => ({ name: $('#mine').value })),
};

const changes = {
  save: async el => { if (el.value && await run('save_use', { id: el.value })) await reload(); },
  condition: then('condition_set', el => ({ name: el.value })),
  host: el => run('coop_host', { on: el.checked }),
  mod: el => run('mod_set', { name: el.dataset.arg, on: el.checked }),
  rotate: el => { artChoice.rotate = el.checked; artChoice.pick = pictures[shown].name; run('art_set', artChoice); },
  frame: async el => { if (await run('frame_set', { on: el.checked })) $('.winbtns').hidden = BOOT.frame = el.checked; },
  option: el => run('option_set', { name: el.dataset.arg, value: el.type === 'checkbox' ? el.checked : el.type === 'range' ? +el.value : el.value }),
  pvetab: el => { pveTab = +el.value; drawRows(); },
  pve: async el => {
    const rows = data.tabs[pveTab].rows;
    const r = rows.find(x => x.id === el.dataset.arg);
    if (await run('pve_set', { id: r.id, value: +el.value })) {
      const off = x => Math.abs(x.value - x.default) > 1e-9;
      const before = off(r);
      r.value = +el.value;
      $('#changed').textContent = +$('#changed').textContent + off(r) - before;
    }
  },
};

const forms = {
  save_new: async f => { if (await run('save_new', { name: f.name.value, rows: +f.rows.value, gear: f.gear.checked, money: f.money.checked })) await reload(); },
  save_import: async f => { if (await run('save_import', { path: f.path.value }, 'Importing…')) await reload(); },
  save_rename: async f => { if (await run('save_rename', { id: f.dataset.id, name: f.querySelector('[name=name]').value })) await reload(); },
  server_save: async f => { if (await run('server_save', { mode: f.mode.value, address: f.address.value, socket: f.socket.value, console: f.console.value, punch: f.punch.value })) await reload(); },
  sign: async (f, by) => {
    const op = (by && by.value) || 'sign_in';
    if (await run(op, { server: f.server.value, name: f.name.value, password: f.password.value }, 'Asking the server…')) await reload();
  },
  password: async f => { if (await run('password', { old: f.old.value, new: f.new.value, again: f.again.value }, 'Asking the server…')) await reload(); },
  coop_join: f => run('coop_join', { address: f.address.value }),
  second_copy: f => run('second_copy', { address: f.address.value, player: +f.player.value, width: Math.round(innerWidth * .8), height: Math.round(innerHeight * .8) }),
  keys_set: f => run('keys_set', { modifier: f.modifier.value, key: f.key.value, backup: f.backup.value }),
  preset_save: async f => { if (await run('preset_save', { name: f.querySelector('[name=name]').value })) await reload(); },
};

main.addEventListener('click', e => {
  const b = e.target.closest('[data-act]');
  if (b) actions[b.dataset.act](b.dataset.arg);
});
main.addEventListener('input', e => {
  if (e.target.type === 'range') e.target.nextElementSibling.textContent = e.target.value + (e.target.dataset.arg === 'female' ? '%' : '');
});
main.addEventListener('change', e => {
  const on = e.target.dataset.on;
  if (on) changes[on](e.target);
});
main.addEventListener('submit', async e => {
  e.preventDefault();
  const f = e.target, by = e.submitter;
  if (by) by.disabled = true;
  await forms[f.dataset.form](f, by);
  if (by) by.disabled = false;
});

// ---------------------------------------------------------------- the window

const TABS = { raid: 'Raid', saves: 'Saves', server: 'Server', coop: 'Co-op', account: 'Account', files: 'Game files', linux: 'Linux', mods: 'Mods', settings: 'Settings' };

let opening = 0;
async function open(name, again) {
  const mine = ++opening;
  const scroll = main.scrollTop;
  tab = name;
  $$('nav button').forEach(b => b.setAttribute('aria-selected', b.dataset.t === name));
  let html;
  try { html = await screens[name](); }
  catch (e) { html = `<section class="page"><h1>${TABS[name]}</h1>${plate('This page could not load', `<p class="bad">${esc(e)}</p>`)}</section>`; }
  if (mine !== opening) return;
  main.innerHTML = html;
  main.scrollTop = again ? scroll : 0;
  if (screens[name].after) await screens[name].after();
}

let launching = false;
async function poll() {
  let s;
  try { s = await invoke('status'); } catch { return; }
  $('.who').textContent = `${s.game ? 'Game running' : 'Game not running'} · version ${s.version}`;
  const srv = $('#srv');
  if (srv) {
    srv.previousElementSibling.classList.toggle('on', s.up);
    srv.innerHTML = `${s.local ? 'Server on this PC' : 'Server at ' + esc(s.address)}<br><span class="sub">${s.up ? 'Answering' : s.local ? 'Not running: Play starts the offline stand-in' : 'Not answering'}</span>`;
  }
  const play = $('.play');
  if (play) {
    play.disabled = s.game || s.launching;
    play.textContent = s.game ? 'In game' : s.launching ? 'Starting' : 'Play';
  }
  if (launching && !s.launching && s.play_note) toast(s.play_note, /problem/.test(s.play_note));
  launching = s.launching;
}
setInterval(() => { if (!document.hidden) poll(); }, 4000);

const nav = $('nav');
for (const [id, label] of Object.entries(TABS)) {
  nav.insertAdjacentHTML('beforeend', `<button type="button" role="tab" data-t="${id}" aria-selected="false">${label}</button>`);
}
nav.addEventListener('click', e => { if (e.target.dataset.t) open(e.target.dataset.t); });
$('.winbtns').hidden = !!BOOT.frame;
$$('[data-win]').forEach(b => { b.onclick = () => invoke(b.dataset.win); });
$('header').addEventListener('mousedown', e => { if (e.button === 0 && !BOOT.frame && !e.target.closest('button')) invoke('window_drag'); });
$('header').addEventListener('dblclick', e => { if (!e.target.closest('button')) invoke('window_maximize'); });

(async () => {
  // the pictures first, so every page has its background
  try { setPictures(await invoke('raid')); } catch { /* the Raid page says why */ }
  await open(TABS[BOOT.page] ? BOOT.page : 'raid');
  poll();
})();

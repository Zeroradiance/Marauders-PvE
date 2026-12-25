// The launcher's screens. Every action is one `api` call into the program (src/ops.rs).
'use strict';
const invoke = (op, args) => window.__TAURI__.core.invoke('api', { op, args: args || {} });
const art = path => window.__TAURI__.core.convertFileSrc(path, 'art');
const esc = v => String(v ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const $ = (s, el = document) => el.querySelector(s);
const $$ = (s, el = document) => [...el.querySelectorAll(s)];
const BOOT = window.BOOT || {};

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

function confirmed(text, yes = 'Do it', no = 'Keep it') {
  const d = $('#ask');
  $('p', d).textContent = text;
  $('[value=yes]', d).textContent = yes;
  $('[value=no]', d).textContent = no;
  d.returnValue = 'no';
  d.showModal();
  return new Promise(done => d.addEventListener('close', () => done(d.returnValue === 'yes'), { once: true }));
}

const line = (title, small, right = '') => `<div class="line"><div>${title}${small ? `<small>${small}</small>` : ''}</div>${right}</div>`;
const button = (label, act, arg = '', cls = 'sm') => `<button type="button" class="${cls}" data-act="${act}" data-arg="${esc(arg)}">${label}</button>`;
// A card's header opens and closes it, says what is inside, and it stays as it was left.
const isOpen = (id, byDefault) => { const v = localStorage.getItem('open:' + id); return v === null ? byDefault : v === '1'; };
const card = (id, title, peek, body, open = true) => {
  const o = isOpen(id, open);
  return `<section class="plate${o ? '' : ' closed'}" data-card="${id}"><h2><button type="button" class="hd" data-act="toggle" data-arg="${id}" aria-expanded="${o}">
    <span class="t">${title}</span><span class="peek" data-peek="${id}">${peek}</span></button></h2><div class="body">${body}</div></section>`;
};
function setOpen(el, open) {
  el.classList.toggle('closed', !open);
  $('.hd', el).setAttribute('aria-expanded', open);
  localStorage.setItem('open:' + el.dataset.card, open ? '1' : '0');
}
const setPeek = (id, html) => { const el = $(`[data-peek="${id}"]`); if (el) el.innerHTML = html; };
const bad = text => `<span class="bad">${text}</span>`;
const count = (n, word, many = word + 's') => `${n} ${n === 1 ? word : many}`;
/** A page of cards, a row at a time: one card takes the width, two share it and are as tall as each other. */
const page = (title, rows, intro = '') => `<section class="page"><div class="head"><h1>${title}</h1>
  ${rows.flat().length > 2 ? `<div class="btns">${button('Expand all', 'all', 1)}${button('Collapse all', 'all', 0)}</div>` : ''}</div>
  ${intro}${rows.map(r => `<div class="cards n${r.length}">${r.join('')}</div>`).join('')}</section>`;

const later = '<span class="tag">Not built yet</span>';
const options = (list, chosen, label = x => x) => list.map(x => `<option value="${esc(x)}"${x === chosen ? ' selected' : ''}>${esc(label(x))}</option>`).join('');

// ---------------------------------------------------------------- artwork

let pictures = [], storeArt = true;
let artChoice = { rotate: true, pick: null }, shown = 0, front = 0;

function setPictures(raid) {
  pictures = raid.pictures.map((name, i) => ({ name, url: art('pic/' + i) }));
  artChoice = { rotate: raid.art.rotate !== false, pick: raid.art.pick ?? null };
  const i = pictures.findIndex(p => p.name === artChoice.pick);
  if (i >= 0 && !artChoice.rotate) shown = i;
  shown = pictures.length ? shown % pictures.length : 0;
  // no real picture: a plain dark page, never a drawing
  document.documentElement.style.setProperty('--art', pictures.length ? `url("${new URL(pictures[shown].url, location.href)}")` : 'none');
}

function show(i) {
  if (!pictures.length) return;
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
  const raid = await invoke('raid');
  setPictures(raid);
  data = raid;
  const map = raid.maps.find(m => m.id === raid.map);
  const condition = raid.conditions.find(c => c.name === raid.condition) || raid.conditions[0];
  const forced = condition.maps.map(id => (raid.maps.find(m => m.id === id) || {}).name || id);
  const active = raid.saves.find(s => s.active);
  return `<section id="home">
  <div class="banner"><div class="shot"></div><div class="shot"></div>
    ${pictures.length > 1 ? `<div class="flip">${button('&#8249;', 'flip', -1, '')}${button('&#8250;', 'flip', 1, '')}</div>` : ''}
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
  await poll(true);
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
  const inPlay = data.find(s => s.active), damaged = data.filter(s => s.damaged).length;
  return page('Saves', [[
    card('saves', 'Your saves', `${count(data.length, 'save')}${inPlay ? `, ${esc(inPlay.name)} in play` : ''}${damaged ? ' ' + bad(damaged + ' damaged') : ''}`,
      (rows || '<p class="sub">No saves yet. Play once and the first one lands here, or make one below.</p>') + '<p class="sub">Play uses the save marked in play; closing the game puts its state back.</p>')], [
    card('save_new', 'New save', 'Name, stash rows, starting gear, money', `<form data-form="save_new">
    <div class="fields"><div><label>Name</label><input name="name" placeholder="Weekend raider"></div>
    <div><label>Stash rows (15 is normal, 25 the most)</label><input name="rows" type="number" min="10" max="25" value="15"></div></div>
    <label class="check"><input type="checkbox" name="gear"> Starting gear: top guns, ammo and armour in the stash</label>
    <label class="check"><input type="checkbox" name="money"> Infinite money</label>
    <div class="btns"><button class="sm go">Create</button></div></form>`),
    card('save_import', 'Import', 'A backup zip or a save folder', `<p class="sub">A backup zip, one save folder, or an older install's folder. Nothing at the source is changed.</p>
    <form data-form="save_import"><input name="path" placeholder="/path/to/backup.zip or folder" aria-label="Path to import"><div class="btns"><button class="sm">Import</button></div></form>`)]]);
};

screens.server = async () => {
  const [s, status] = await Promise.all([invoke('server'), invoke('status', { probe: true })]);
  data = s;
  const choice = (mode, title, text) => `<label class="choice"><input type="radio" name="mode" value="${mode}"${s.mode === mode ? ' checked' : ''}><b>${title}</b><span>${text}</span></label>`;
  const where = { local: 'On this PC', friend: "A friend's PC", own: 'A server of your own' }[s.mode];
  return page("Where's your server?", [[
    card('server_where', 'Server', where, `<form data-form="server_save">
    ${choice('local', 'On this PC', 'Your saves stay here.')}
    ${choice('friend', "A friend's PC", 'Point the game at their address. Your saves stay here.')}
    ${choice('own', 'A server of your own', 'A home server or rented machine. Your saves live there.')}
    <div class="fields" style="margin-top:14px"><div><label>Server address (for the last two)</label><input name="address" placeholder="192.168.1.20:7350" value="${s.mode === 'local' ? '' : esc(s.address)}"></div></div>
    <div class="fields"><div><label>Server port</label><input name="socket" type="number" value="${s.socket}"></div>
      <div><label>Dashboard port</label><input name="console" type="number" value="${s.console}"></div>
      <div><label>Connection helper port</label><input name="punch" type="number" value="${s.punch}"></div></div>
    <div class="btns"><button class="sm go">Save</button>${button('Test connection', 'test', '', 'act')}</div>
  </form>`),
    card('server_conn', 'Connection', status.up ? `<span class="ok">${esc(s.address)} answering</span>` : `${esc(s.address)}, nothing answering`, `
    ${line('Pointed at', esc(s.address), `<span class="${status.up ? 'ok' : 'sub'}" id="conn">${status.up ? 'Answering' : 'Nothing answering'}</span>`)}
    ${line('Server on this PC', s.pid ? `Started from here, process ${s.pid}` : 'Not started from here', button('Start', 'server_start') + button('Stop', 'server_stop'))}
    ${line('Server dashboard', 'Players, saves and logs in your browser. Admin sign-in needs MARAUDERS_CONSOLE_PASSWORD set where the server is started.', button('Open dashboard', 'dashboard', '', 'act'))}
    ${line('Server log', 'backend/server.log, for a server started from here', button('Open', 'open_log', 'server'))}`)]]);
};

screens.account = async () => {
  const a = await invoke('account');
  data = a;
  if (a.note) toast(a.note, true);
  const field = (name, label, type = 'text', value = '') => `<div><label>${label}</label><input name="${name}" type="${type}" value="${esc(value)}" autocomplete="off"></div>`;
  let cards;
  if (!a.signed) {
    cards = [card('sign', 'Sign in', 'Not signed in', `<form data-form="sign">
      <div class="fields">${field('server', 'Server address, like 192.168.1.20:7350', 'text', a.server || '')}</div>
      <div class="fields">${field('name', 'Name')}${field('password', 'Password (8 characters or more)', 'password')}</div>
      <div class="btns"><button class="sm go" value="sign_in">Sign in</button><button class="sm" value="sign_up">Create account</button></div></form>`)];
  } else {
    const reset = a.signed.must_change;
    cards = [card('signed', 'Signed in', esc(a.signed.username), line(esc(a.signed.username), `Player ${a.signed.number}, on ${esc(a.server)}`, button('Sign out', 'sign_out'))),
      card(reset ? 'password_reset' : 'password', reset ? 'Pick a new password' : 'Change password', reset ? bad('Your password was reset') : '', `${reset ? '<p class="warn">Your password was reset. Pick a new one to play signed in.</p>' : ''}
      <form data-form="password"><div class="fields">${field('old', 'Current (or temporary) password', 'password')}${field('new', 'New password', 'password')}${field('again', 'New password again', 'password')}</div>
      <div class="btns"><button class="sm go">Save password</button></div></form>`, reset)];
  }
  return page('Account', [cards], '<p class="sub">Your account on a Marauders PvE server. Friends find you by this name.</p>');
};

screens.coop = async () => {
  const c = await invoke('coop');
  return page('Co-op', [[
    card('host', 'Host your raids', c.host ? 'On' : 'Off', `<label class="check"><input type="checkbox" data-on="host"${c.host ? ' checked' : ''}> Friends can join my raids (UDP 7777, once you're in the raid)</label>
    <p class="sub">Each player plays from their own save; nothing of the stash is shared. Network setup: docs/COOP.md.</p>
    <p>${c.addresses.length ? 'Your addresses: ' + esc(c.addresses.join(', ')) : 'No network address found.'}</p>`),
    card('join', "Join a friend's raid", c.last ? 'Last: ' + esc(c.last) : 'By their address', `<form data-form="coop_join"><label>Their address</label><input name="address" value="${esc(c.last)}" placeholder="192.168.1.20 or 10.147.17.5:7777"><p class="sub">The save you picked plays; the game connects from its menu.</p><div class="btns"><button class="sm go">Join</button></div></form>`)]])
    .replace(/<\/section>$/, `<p class="sub">Testing with two copies on this PC is a developer tool. ${button('Open it under Mods', 'go', 'mods')}</p></section>`);
};

screens.files = async () => {
  const f = await invoke('files');
  data = f;
  return page('Game files', [[
    card('copy', 'Your game', f.steam ? `${f.built ? 'Copy built' : 'No copy yet'}, build ${esc(f.build || 'unknown')}` : bad('Steam copy not found'),
      line('Your Steam copy', f.steam ? esc(f.steam) + '. Only read, never changed.' : 'Install Marauders in Steam, or set config/game_path.txt.', `<span class="${f.steam ? 'ok' : 'bad'}">${f.steam ? 'Found' : 'Not found'}</span>`)
    + line('Game build', f.build ? esc(f.build) : 'Unknown')
    + line('Launcher copy', f.built ? esc(f.copy) : 'Made on the first Play: large files are linked, changed files are real copies.', button(f.built ? 'Rebuild copy' : 'Build copy', 'rebuild_copy'))
    + line('Ownership check', 'Asking Steam whether this account owns the game', later)
    + line('Check file hashes', '', later)
    + line('Your player ID', f.player ? esc(f.player) : 'Made on the first start', f.player ? button('Copy ID', 'copy_id') : ''))], [
    card('updates', 'Updates', 'Version ' + esc(f.version), `<p class="sub">The check reads the public releases; it carries nothing about you.</p>
    <div class="btns">${button('Check for updates', 'update_check')}${button('Install latest', 'update_install')}</div>`),
    card('report', 'Report a problem', 'A zip of logs on your Desktop', `<p class="sub">One zip on your Desktop with the logs, the newest crash report and the build number, stripped of what identifies you.</p>
    <div class="btns">${button('Build report zip', 'report')}</div>`)]]);
};

screens.linux = async () => {
  const l = await invoke('linux');
  data = l;
  l.vars = []; l.comments = []; l.saved = null; l.allBuilds = false;
  for (const raw of l.env.split('\n')) {
    const t = raw.trim();
    if (!t) continue;
    if (t.startsWith('#') || !t.includes('=')) l.comments.push(raw);
    else l.vars.push(splitVar(t));
  }
  l.vars = l.vars.filter(v => v[0] !== 'PROTON_DISABLE_LSTEAMCLIENT');
  const sw = (id, label, note, have = true) => `<label class="check"><input type="checkbox" data-on="switch" data-sw="${id}"${l.toggles[id] ? ' checked' : ''}${have || l.toggles[id] ? '' : ' disabled'}> ${label}</label>
    <p class="sub">${have ? note : `Not installed on this PC. ${note}`}</p>`;
  return page('Linux', [[
    card('proton', 'Proton', '', '<div id="builds"></div>')], [
    card('proton_get', 'Download Proton builds', 'GE-Proton, Proton-CachyOS, DW-Proton, Proton-Wineland',
      `<div class="pick"><div><label for="src">From</label><select id="src">${l.sources.map(s => `<option value="${s.id}">${esc(s.label)}</option>`).join('')}</select></div>${button('Show releases', 'releases', '', 'sm go')}</div>
      <p class="sub">Nothing is downloaded until you press Download and confirm. Builds go into ${esc(l.tools || 'Steam\'s compatibilitytools.d (no Steam folder found)')}, so Steam and other launchers see them too.</p>
      <div id="job"></div><div id="rels" class="twocol"></div>`)], [
    card('switches', 'Performance and display', '', sw('mangohud', 'MangoHud', 'Frame rate and load drawn over the game (MANGOHUD=1).', l.has.mangohud)
      + sw('gamemode', 'GameMode', 'The game is started through gamemoderun.', l.has.gamemode)
      + sw('wayland', 'Wayland', 'Proton draws to Wayland itself (PROTON_ENABLE_WAYLAND=1). Proton-Wineland does so already.')),
    card('launch', 'Launch arguments and prefix', '', `<div><label for="args">Launch arguments</label><input id="args" value="${esc(l.args)}" placeholder="-windowed"></div>
    <div style="margin-top:12px"><label for="pfx">Wine prefix folder (empty: the launcher's own)</label><input id="pfx" value="${esc(l.prefix)}"></div>`)], [
    card('env', 'Environment variables', '', `<div class="env"><input value="PROTON_DISABLE_LSTEAMCLIENT" disabled aria-label="Name"><input value="1" disabled aria-label="Value"><span class="sub">Required</span></div>
    <div id="vars"></div><div class="btns">${button('Add variable', 'var_add')}</div>`),
    card('library', 'Saved variables and arguments', '', `<div id="lib"></div>
    <form data-form="lib_save"><div class="fields"><div><label>Name</label><input name="name" placeholder="What it is for"></div>
      <div><label>Kind</label><select name="kind" aria-label="Kind"><option value="env">Variable</option><option value="arg">Launch argument</option></select></div></div>
      <div class="fields"><div><label>Value</label><input name="value" placeholder="NAME=value or -argument"></div>
      <div><label>For Proton</label><select name="proton" aria-label="For Proton"><option value="">Every build</option>${l.protons.map(p => `<option>${esc(p.name)}</option>`).join('')}</select></div></div>
      <div class="btns"><button class="sm">Save to list</button>${button('Clear', 'lib_clear')}</div></form>`)]],
    `<div class="btns">${button('Save Linux settings', 'linux_save', '', 'sm go')}${button('Save and play', 'linux_play', '', 'act')}<span class="warn" id="unsaved" hidden>Not saved yet</span></div>`);
};
screens.linux.after = () => {
  drawProtons(); drawVars(); drawLibrary(); drawReleases();
  data.saved = JSON.stringify(linuxValues());
  marks();
  pollJob();
};

const splitVar = t => [t.slice(0, t.indexOf('=')).trim(), t.slice(t.indexOf('=') + 1).trim()];
const words = t => t.split(/\s+/).filter(Boolean);
const size = n => (n >= 1e9 ? (n / 1e9).toFixed(2) + ' GB' : Math.round(n / 1e6) + ' MB');
const testedTag = '<span class="tag">Run with Marauders</span>';
const chosenBuild = () => data.protons.find(p => p.chosen);
let shownReleases = null, jobTimer, downloading = false;

function drawProtons() {
  const chosen = chosenBuild();
  setPeek('proton', !data.protons.length ? bad('None found') : `${chosen ? 'Using ' + esc(chosen.name) + ', ' : ''}${count(data.protons.length, 'build')} installed`);
  $('#builds').innerHTML = data.protons.length ? data.protons.map(p => line(`${esc(p.name)} ${p.tested ? testedTag : ''}`, esc(p.path),
    `<div class="acts">${p.chosen ? '<span class="ok">In use</span>' : button('Use', 'proton', p.path)}${p.removable ? button('Remove', 'proton_remove', p.path) : ''}</div>`)).join('')
    : '<p class="bad">No Proton builds found in Steam\'s folders. Download one below.</p>';
}

function drawReleases() {
  const r = shownReleases;
  if (!r) return;
  $('#src').value = r.source;
  $('#rels').innerHTML = r.releases.map(x => line(`${esc(x.tag)} ${x.tested ? testedTag : ''}`, `${esc(x.date)}, ${size(x.size)}, checked by ${x.check}`,
    x.installed ? '<span class="ok">Installed</span>' : button('Download', 'proton_get', x.tag))).join('') || '<p class="sub">No release with a checksum was found.</p>';
}

async function pollJob() {
  clearTimeout(jobTimer);
  const j = await invoke('proton_job');
  if (tab !== 'linux') return;
  const percent = j.total ? Math.floor(100 * j.done / j.total) : 0;
  setPeek('proton_get', j.active ? `${esc(j.name)}: ${esc(j.stage)} ${percent}%` : j.error ? bad(`${esc(j.name)}: not installed`) : 'GE-Proton, Proton-CachyOS, DW-Proton, Proton-Wineland');
  $('#job').innerHTML = !j.name ? '' : j.active
    ? `<div class="job"><div><b>${esc(j.name)}</b>: ${esc(j.stage)}${j.stage === 'Downloading' ? `, ${size(j.done)} of ${size(j.total)}` : ''}</div>
       <progress${j.stage === 'Downloading' ? ` max="${j.total}" value="${j.done}"` : ''}></progress>${button('Cancel', 'proton_cancel')}</div>`
    : `<p class="${j.error ? 'bad' : 'ok'}">${esc(j.name)}: ${esc(j.stage)}. ${esc(j.error)}</p>`;
  if (j.active) {
    downloading = true;
    jobTimer = setTimeout(pollJob, 500);
  } else if (downloading) {
    downloading = false;
    if (!j.error && shownReleases) shownReleases.releases.forEach(x => { if (x.tag === j.name) x.installed = true; });
    data.protons = (await invoke('linux')).protons;
    drawProtons(); drawReleases(); drawLibrary();
  }
}

function drawVars() {
  $('#vars').innerHTML = data.vars.map((v, i) => `<div class="env"><input data-var="${i}" data-at="0" value="${esc(v[0])}" aria-label="Name" placeholder="NAME"><input data-var="${i}" data-at="1" value="${esc(v[1])}" aria-label="Value" placeholder="value">${button('Remove', 'var_remove', i)}</div>`).join('');
}
const readVars = () => $$('[data-var]').forEach(i => { data.vars[i.dataset.var][i.dataset.at] = i.value; });

/** Whether a saved entry is in the boxes now. */
function inUse(e) {
  if (e.kind === 'env') { const [k, v] = splitVar(e.value); return data.vars.some(x => x[0] === k && x[1] === v); }
  const have = words($('#args').value);
  return words(e.value).every(w => have.includes(w));
}

function drawLibrary() {
  readVars();
  const build = (chosenBuild() || {}).name;
  const fits = e => data.allBuilds || !e.proton || e.proton === build;
  const hidden = data.library.filter(e => !fits(e)).length;
  setPeek('library', `${count(data.library.length, 'entry', 'entries')}${hidden ? `, ${hidden} for other builds` : ''}`);
  $('#lib').innerHTML = data.library.map((e, i) => !fits(e) ? '' : line(esc(e.name), `<code>${esc(e.value)}</code> ${e.kind === 'env' ? 'variable' : 'argument'}, ${e.proton ? 'for ' + esc(e.proton) : 'every build'}`,
    `<div class="acts">${inUse(e) ? button('Take out', 'lib_toggle', i, 'sm go') : button('Add', 'lib_toggle', i)}${button('Edit', 'lib_edit', i)}${button('Delete', 'lib_delete', i)}</div>`)).join('')
    + (hidden || data.allBuilds ? `<label class="check"><input type="checkbox" data-on="all_builds"${data.allBuilds ? ' checked' : ''}> Show entries for other builds</label>` : '');
}

function linuxValues() {
  readVars();
  const lines = [...data.comments, ...data.vars.filter(v => v[0] || v[1]).map(v => `${v[0].trim()}=${v[1]}`)];
  const toggles = Object.fromEntries($$('[data-sw]').map(i => [i.dataset.sw, i.checked]));
  return { proton: data.proton, prefix: $('#pfx').value, args: $('#args').value, env: lines.map(l => l + '\n').join(''), toggles };
}

/** What each closed card says, and whether there is something to save. */
function marks() {
  if (tab !== 'linux' || !data.saved) return;
  const now = linuxValues(), was = JSON.parse(data.saved);
  const note = (id, text, changed) => setPeek(id, changed ? `${text} <span class="warn">not saved</span>` : text);
  const on = Object.entries(now.toggles).filter(t => t[1]).map(t => ({ mangohud: 'MangoHud', gamemode: 'GameMode', wayland: 'Wayland' })[t[0]]);
  note('switches', on.length ? on.join(', ') + ' on' : 'All off', JSON.stringify(now.toggles) !== JSON.stringify(was.toggles));
  note('launch', `${now.args ? esc(now.args) : 'No arguments'}${now.prefix ? ', own folder' : ''}`, now.args !== was.args || now.prefix !== was.prefix);
  note('env', count(data.vars.length + 1, 'variable'), now.env !== was.env);
  $('#unsaved').hidden = JSON.stringify(now) === data.saved;
}

async function saveLinux() {
  const values = linuxValues();
  const ok = await run('linux_save', values);
  if (ok) { data.saved = JSON.stringify(values); marks(); }
  return ok;
}

// the second copy is another player: its own sign-in, on the same server
let secondPlayer = 2;
function secondAccount(a) {
  const field = (name, label, type = 'text') => `<div><label>${label}</label><input name="${name}" type="${type}" autocomplete="off"></div>`;
  const who = `Player ${secondPlayer}'s account`;
  if (!a.server) return line(who, 'Sign in on the Account page first: the second copy uses the same server.', button('Account', 'go', 'account'));
  if (!a.signed) return `<form data-form="second_sign"><p class="sub">${who}: give the second copy its own name, or it plays signed out.</p>
    <div class="fields">${field('name', 'Name')}${field('password', 'Password (8 characters or more)', 'password')}</div>
    <div class="btns"><button class="sm" value="sign_in">Sign in</button><button class="sm" value="sign_up">Create account</button></div></form>`;
  return line(who, `${esc(a.signed.username)}, player ${a.signed.number}`, button('Sign out', 'second_out'))
    + (a.signed.must_change ? `<form data-form="second_password"><p class="warn">This password was reset. Pick a new one.</p>
    <div class="fields">${field('old', 'Temporary password', 'password')}${field('new', 'New password', 'password')}${field('again', 'New password again', 'password')}</div>
    <div class="btns"><button class="sm">Save password</button></div></form>` : '');
}

screens.mods = async () => {
  const [m, c, a] = await Promise.all([invoke('mods'), invoke('coop'), invoke('account', { player: secondPlayer })]);
  if (a.note) toast(a.note, true);
  data = m;
  const key = (id, label, i) => `<div><label>${label}</label><input name="${id}" value="${esc(m.keys[i])}"></div>`;
  return page('Mods', [[
    card('dev', 'Developer tools', `${m.mods.filter(x => x.on).length} of ${m.mods.length} on`, '<p class="sub">Diagnostic leftovers. Keep them off unless you are using them: a couple are heavy in raids.</p>'
    + m.mods.map(x => line(esc(x.name), esc(x.about), `<input type="checkbox" data-on="mod" data-arg="${esc(x.name)}" aria-label="${esc(x.name)}"${x.on ? ' checked' : ''}>`)).join('')),
    card('second', 'Second copy on this PC', 'Developer testing: two copies, both logs', `<p class="sub">A tool for testing and debugging co-op, not a way to play: starts a second copy as another player on your server, which joins your raid once its menu is up. Start the server and your raid first, with hosting on.</p>
    <form data-form="second_copy"><div class="fields"><div><label>Host address</label><input name="address" value="${esc(c.last || '127.0.0.1')}"></div><div><label>Second copy's player number</label><input name="player" type="number" min="2" max="9" value="${secondPlayer}" data-on="second_player"></div></div>
    <div class="btns"><button class="sm go">Start second copy</button></div></form>
    ${secondAccount(a)}
    ${line('First copy', 'Its launch log, and the log of a server started from here', `<div class="acts">${button('Launch log', 'open_log', 'launch')}${button('Server log', 'open_log', 'server')}</div>`)}
    ${line('Second copy', 'backend/joiner&lt;number&gt;_launch.log; its files are in backend/joiners', button('Launch log', 'joiner_log'))}
    ${line('Game log while running (UE4SS)', 'Both copies run from one game folder, so they share this file', button('Open', 'open_log', 'live'))}`)], [
    card('logs', 'Logs', 'Game, control plane, launch', line('Last game log (UE4SS)', 'Saved when the game closes', button('Open', 'open_log', 'game'))
    + line('Native control-plane log', "In the game's Binaries folder", button('Open', 'open_log', 'native'))
    + line('Launch log', 'What the launcher did on the last Play', button('Open', 'open_log', 'launch')), false),
    card('keys', 'Overlay keys', esc(`${m.keys[0]} + ${m.keys[1]}, or ${m.keys[2]}`), `<p class="sub">Show or hide the in-game overlay. The UE4SS window itself still opens with Ctrl+O.</p>
    <form data-form="keys_set"><div class="fields">${key('modifier', 'Combination', 0)}${key('key', 'plus', 1)}${key('backup', 'Backup key', 2)}</div><div class="btns"><button class="sm">Save keys</button></div></form>`, false)], [
    card('player_mods', 'Player mods', 'Not designed yet', '<p class="sub">Mod support has not been designed. This is where it will go.</p>', false)]]);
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
  data.peeks = () => {
    setPeek('raid', esc(`Length: ${minutes(s.length)}. Gate: ${minutes(s.gate)}. Women: ${s.female}%`));
    setPeek('artwork', `${artChoice.rotate ? 'Changing' : 'One picture'}, ${count(pictures.length, 'picture')}`);
    setPeek('window', s.frame ? 'System title bar shown' : 'System title bar hidden');
  };
  return page('Settings', [[
    card('pve', 'Bots and PvE', s.tabs.length ? `<span id="changed">${s.changed}</span> changed from the game's defaults` : 'No settings list yet', s.tabs.length ? `<p class="sub">The same settings as the lobby's F10 menu.</p>
    <div class="row"><div>Section</div><select data-on="pvetab" aria-label="Section">${s.tabs.map((t, i) => `<option value="${i}"${i === pveTab ? ' selected' : ''}>${esc(t.name)}</option>`).join('')}</select></div><div id="rows" class="twocol"></div>`
    : '<p class="sub">It appears after the game has run once with the mod.</p>')], [
    card('raid', 'Raid', '', row('Raid length', "The game's own is 25 minutes", select('length', s.lengths, s.length, minutes))
    + row('Space gate', 'When it arrives in a raid', select('gate', s.gates, s.gate, minutes))
    + row('Women among other characters', 'Percent', `<div class="val"><input type="range" min="0" max="100" value="${s.female}" data-on="option" data-arg="female" aria-label="Women among other characters"><output>${s.female}%</output></div>`)
    + row('Skip the intro splash', '', `<input type="checkbox" data-on="option" data-arg="skip" aria-label="Skip the intro splash"${s.skip ? ' checked' : ''}>`)
    + row('Start a raid by itself, once', 'Fires at the splash on the next start', button('Arm auto-raid', 'auto_raid'))),
    card('presets', 'Presets', `${count(s.ai_presets.length, 'difficulty preset')}, ${s.presets.length} of yours`, `${s.ai_presets.length ? `<div class="row"><div>Difficulty<small>Replaces the changed settings with the preset's</small></div><div class="val wideval"><select id="ai" aria-label="Difficulty preset">${options(s.ai_presets)}</select>${button('Apply', 'preset_apply')}</div></div>` : ''}
    ${s.presets.length ? `<div class="row"><div>Your presets</div><div class="val wideval"><select id="mine" aria-label="Your preset">${options(s.presets)}</select>${button('Load', 'preset_load')}</div></div>` : ''}
    <form data-form="preset_save"><div class="row"><div>Save the settings as they are<small>Under a name of yours</small></div><div class="val wideval"><input name="name" placeholder="Name" aria-label="Preset name"><button class="sm">Save</button></div></div></form>`)], [
    card('artwork', 'Artwork', '', `<label class="check"><input type="checkbox" data-on="rotate"${artChoice.rotate ? ' checked' : ''}> Change the Raid picture every few seconds</label>
    <label class="check"><input type="checkbox" data-on="store_art"${storeArt ? ' checked' : ''}> Fetch the game's store screenshots from Steam, once</label>
    <p class="sub">The art Steam has saved on this PC, the store screenshots, and your own from config/artwork.${pictures.length ? '' : ' None found, so the window is plain.'}</p>
    <div class="thumbs" role="group" aria-label="Pictures">${pictures.map((p, i) => `<button type="button" data-act="pick" data-arg="${i}" title="${esc(p.name)}" aria-label="${esc(p.name)}" aria-pressed="${i === shown}" style="background-image:url(&quot;${esc(p.url)}&quot;)"></button>`).join('')}</div>`, false)], [
    card('window', 'Window', '', `<label class="check"><input type="checkbox" data-on="frame"${s.frame ? ' checked' : ''}> Show the system title bar</label>`, false),
    card('graphics', 'Graphics and hosting', 'Not built yet', row('Upscaler', 'DLSS needs an NVIDIA RTX card', later) + row('Render scale', '', later) + row('Where bots are worked out', 'A separate game host would take load off your PC', later), false)], [
    card('about', 'About', 'Marauders PvE launcher', `<p class="sub">A self-hosted, offline-capable PvE build of Marauders: one launcher, one Rust backend, bots and raids on your own machine. What you change here are the files the game and its mod read.</p>
    <p class="sub">Source: github.com/Zeroradiance/Marauders-PvE</p>`, false)]]);
};
screens.settings.after = () => { drawRows(); data.peeks(); };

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
  all: on => $$('.plate').forEach(el => setOpen(el, !!+on)),
  toggle: id => { const el = $(`[data-card="${id}"]`); setOpen(el, el.classList.contains('closed')); },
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
  second_out: then('sign_out', () => ({ player: secondPlayer })),
  rebuild_copy: async () => { if (await run('rebuild_copy', {}, 'Checking the game copy. The first time takes a while…')) await reload(); },
  copy_id: async () => { await navigator.clipboard.writeText(data.player); toast('Copied.'); },
  update_check: () => run('update_check', {}, 'Checking…'),
  update_install: async () => { if (await confirmed('Download the newest release and install it over this one?')) await run('update_install', {}, 'Installing. Big parts take a while…'); },
  report: () => run('report', {}, 'Gathering…'),
  proton: async path => {
    data.proton = path;
    data.protons.forEach(p => { p.chosen = p.path === path; });
    if (await saveLinux()) { drawProtons(); drawLibrary(); }
  },
  proton_remove: async path => {
    const p = data.protons.find(x => x.path === path);
    if (!await confirmed(`Remove ${p.name}?\n${p.path} is deleted for Steam and every other launcher too.`, 'Remove')) return;
    if (await run('proton_remove', { path }, 'Removing…')) { data.protons = (await invoke('linux')).protons; drawProtons(); drawLibrary(); }
  },
  releases: async () => {
    const source = $('#src').value;
    toast('Asking for the releases…');
    try {
      shownReleases = { source, ...await invoke('proton_releases', { source }) };
      toast('');
      drawReleases();
    } catch (e) { toast(String(e), true); }
  },
  proton_get: async tag => {
    const r = shownReleases, x = r.releases.find(v => v.tag === tag);
    if (!await confirmed(`Download ${x.tag}?\n${x.file}, ${size(x.size)}, from ${r.from}. Its ${x.check} is checked before anything is installed into ${data.tools}.`, 'Download', 'Not now')) return;
    if (await run('proton_install', { source: r.source, tag })) { downloading = true; pollJob(); }
  },
  proton_cancel: () => run('proton_cancel'),
  lib_toggle: i => {
    readVars();
    const e = data.library[i], on = inUse(e);
    if (e.kind === 'env') {
      const [k, v] = splitVar(e.value);
      const at = data.vars.findIndex(x => x[0] === k);
      if (on) data.vars.splice(at, 1);
      else if (at >= 0) data.vars[at][1] = v;
      else data.vars.push([k, v]);
      drawVars();
    } else {
      const mine = words(e.value), have = words($('#args').value);
      $('#args').value = (on ? have.filter(w => !mine.includes(w)) : [...have, ...mine.filter(w => !have.includes(w))]).join(' ');
    }
    drawLibrary(); marks();
  },
  lib_edit: i => {
    const e = data.library[i], f = $('[data-form=lib_save]');
    f.dataset.i = i;
    for (const k of ['name', 'kind', 'value', 'proton']) f.querySelector(`[name=${k}]`).value = e[k];
    $('button.sm', f).textContent = 'Save changes';
    f.querySelector('[name=name]').focus();
  },
  lib_clear: () => { const f = $('[data-form=lib_save]'); f.reset(); delete f.dataset.i; $('button.sm', f).textContent = 'Save to list'; },
  lib_delete: async i => {
    if (!await confirmed(`Delete "${data.library[i].name}" from your list?`, 'Delete')) return;
    if (await run('lib_delete', { i: +i })) { data.library = (await invoke('linux')).library; actions.lib_clear(); drawLibrary(); }
  },
  joiner_log: () => run('open_log', { which: 'joiner', player: +$('[data-form=second_copy] [name=player]').value }),
  var_add: () => { readVars(); data.vars.push(['', '']); drawVars(); marks(); },
  var_remove: i => { readVars(); data.vars.splice(+i, 1); drawVars(); drawLibrary(); marks(); },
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
  switch: () => {},
  second_player: async el => { secondPlayer = Math.min(9, Math.max(2, +el.value || 2)); await reload(); },
  all_builds: el => { data.allBuilds = el.checked; drawLibrary(); },
  store_art: async el => { if (await run('store_art', { on: el.checked }, el.checked ? 'Asking Steam…' : '')) await reload(); },
  save: async el => { if (el.value && await run('save_use', { id: el.value })) await reload(); },
  condition: then('condition_set', el => ({ name: el.value })),
  host: async el => { if (await run('coop_host', { on: el.checked })) setPeek('host', el.checked ? 'On' : 'Off'); },
  mod: async el => {
    if (await run('mod_set', { name: el.dataset.arg, on: el.checked })) setPeek('dev', `${$$('[data-on=mod]:checked').length} of ${data.mods.length} on`);
  },
  rotate: el => { artChoice.rotate = el.checked; artChoice.pick = pictures[shown].name; run('art_set', artChoice); data.peeks(); },
  frame: async el => { if (await run('frame_set', { on: el.checked })) { $('.winbtns').hidden = BOOT.frame = data.frame = el.checked; data.peeks(); } },
  option: async el => { if (await run('option_set', { name: el.dataset.arg, value: el.type === 'checkbox' ? el.checked : el.type === 'range' ? +el.value : el.value })) await reload(); },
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
  lib_save: async f => {
    const entry = Object.fromEntries(['name', 'kind', 'value', 'proton'].map(k => [k, f.querySelector(`[name=${k}]`).value]));
    if (await run('lib_save', { ...entry, i: f.dataset.i === undefined ? null : +f.dataset.i })) {
      data.library = (await invoke('linux')).library;
      actions.lib_clear();
      drawLibrary();
    }
  },
  save_new: async f => { if (await run('save_new', { name: f.name.value, rows: +f.rows.value, gear: f.gear.checked, money: f.money.checked })) await reload(); },
  save_import: async f => { if (await run('save_import', { path: f.path.value }, 'Importing…')) await reload(); },
  save_rename: async f => { if (await run('save_rename', { id: f.dataset.id, name: f.querySelector('[name=name]').value })) await reload(); },
  server_save: async f => { if (await run('server_save', { mode: f.mode.value, address: f.address.value, socket: f.socket.value, console: f.console.value, punch: f.punch.value })) await reload(); },
  sign: async (f, by) => {
    const op = (by && by.value) || 'sign_in';
    if (await run(op, { server: f.server.value, name: f.name.value, password: f.password.value }, 'Asking the server…')) await reload();
  },
  password: async f => { if (await run('password', { old: f.old.value, new: f.new.value, again: f.again.value }, 'Asking the server…')) await reload(); },
  second_sign: async (f, by) => {
    if (await run((by && by.value) || 'sign_in', { player: secondPlayer, name: f.name.value, password: f.password.value }, 'Asking the server…')) await reload();
  },
  second_password: async f => { if (await run('password', { player: secondPlayer, old: f.old.value, new: f.new.value, again: f.again.value }, 'Asking the server…')) await reload(); },
  coop_join: f => run('coop_join', { address: f.address.value }),
  second_copy: f => run('second_copy', { address: f.address.value, player: +f.player.value, width: Math.round(innerWidth * .8), height: Math.round(innerHeight * .8) }),
  keys_set: async f => { if (await run('keys_set', { modifier: f.modifier.value, key: f.key.value, backup: f.backup.value })) await reload(); },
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
  marks();
});
// typing in the Linux boxes changes what is in use and what is unsaved
main.addEventListener('input', e => {
  if (tab !== 'linux' || !(e.target.id === 'args' || e.target.id === 'pfx' || e.target.dataset.var !== undefined)) return;
  drawLibrary(); marks();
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
  catch (e) { html = page(TABS[name], [card('failed', 'This page could not load', '', `<p class="bad">${esc(e)}</p>`)]); }
  if (mine !== opening) return;
  main.innerHTML = html;
  if (screens[name].after) await screens[name].after();
  main.scrollTop = again ? scroll : 0;
}

let launching = false, up = false, probed = 0;
async function poll(probe) {
  let s;
  probe = probe || Date.now() - probed > 60000;
  try { s = await invoke('status', { probe }); } catch { return; }
  if (s.up !== null) { up = s.up; probed = Date.now(); }
  $('.who').textContent = `${s.game ? 'Game running' : 'Game not running'} · version ${s.version}`;
  const srv = $('#srv');
  if (srv) {
    srv.previousElementSibling.classList.toggle('on', up);
    srv.innerHTML = `${s.local ? 'Server on this PC' : 'Server at ' + esc(s.address)}<br><span class="sub">${up ? 'Answering' : s.local ? 'Not running: Play starts the offline stand-in' : 'Not answering'}</span>`;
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

if (BOOT.windows) delete TABS.linux;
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

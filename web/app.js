// Fruttyfly Lab glue: poll JSON from the Rust lab, draw, post commands.
// No framework, no build step - the wasm brain build is served separately.
"use strict";
const $ = (id) => document.getElementById(id);
const state = { last: null, consoleCursor: 0, trail: [], sseOpen: false, codeHistory: [] };
const fps = { frames: 0, value: 0 };
const TOKEN = new URLSearchParams(location.search).get("token");
function withToken(url) {
  if (!TOKEN) return url;
  return url + (url.includes("?") ? "&" : "?") + "token=" + encodeURIComponent(TOKEN);
}
async function getJson(url) {
  const res = await fetch(withToken(url), { cache: "no-store" });
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  return res.json();
}
async function postJson(url, body) {
  const res = await fetch(withToken(url), {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body || {}),
  });
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  return res.json();
}
function fmt(v, digits = 2) {
  return typeof v === "number" && isFinite(v) ? v.toFixed(digits) : "-";
}
// --- arena ---------------------------------------------------------------
function drawArena(s) {
  fps.frames++;
  const c = $("arena");
  const g = c.getContext("2d");
  const w = c.width, h = c.height;
  g.clearRect(0, 0, w, h);
  const toPx = (x, y) => [((x + 1) / 2) * w, ((1 - y) / 2) * h];
  // grid
  g.strokeStyle = "#0f1730";
  g.lineWidth = 1;
  for (let i = 1; i < 8; i++) {
    const p = (i / 8) * w;
    g.beginPath(); g.moveTo(p, 0); g.lineTo(p, h); g.stroke(); g.beginPath(); g.moveTo(0, p); g.lineTo(w, p); g.stroke();
  }
  // food
  for (const f of s.world.food) {
    const [x, y] = toPx(f.x, f.y);
    const r = 6 + 16 * Math.max(0, Math.min(1, f.amount));
    const grd = g.createRadialGradient(x, y, 1, x, y, r * 2.2);
    grd.addColorStop(0, "rgba(34,197,94,0.85)");
    grd.addColorStop(1, "rgba(34,197,94,0)");
    g.fillStyle = grd;
    g.beginPath(); g.arc(x, y, r * 2.2, 0, Math.PI * 2); g.fill();
    g.fillStyle = "#22c55e";
    g.beginPath(); g.arc(x, y, r * 0.5, 0, Math.PI * 2); g.fill();
  }
  // trail
  const [fx, fy] = toPx(s.fly.x, s.fly.y);
  state.trail.push([fx, fy]);
  if (state.trail.length > 120) state.trail.shift();
  g.strokeStyle = "rgba(109,90,224,0.45)";
  g.lineWidth = 2;
  g.beginPath();
  state.trail.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
  g.stroke();
  // fly: glow + wings + body + head, drawn along the heading
  g.save();
  g.translate(fx, fy);
  g.fillStyle = "rgba(109,90,224,0.18)";
  g.beginPath(); g.arc(0, 0, 18, 0, Math.PI * 2); g.fill();
  g.rotate(-s.fly.heading);
  g.fillStyle = "rgba(216,226,240,0.30)";
  g.beginPath(); g.ellipse(-1, -8, 12, 5, -0.5, 0, Math.PI * 2); g.fill();
  g.beginPath(); g.ellipse(-1, 8, 12, 5, 0.5, 0, Math.PI * 2); g.fill();
  g.fillStyle = "#d8e2f0";
  g.beginPath(); g.ellipse(0, 0, 10, 4.5, 0, 0, Math.PI * 2); g.fill();
  g.fillStyle = "#6d5ae0";
  g.beginPath(); g.arc(8, 0, 4, 0, Math.PI * 2); g.fill();
  g.strokeStyle = "rgba(216,226,240,0.5)";
  g.lineWidth = 1;
  g.beginPath(); g.moveTo(12, 0); g.lineTo(18, 0); g.stroke();
  g.restore();
  // energy ring
  g.strokeStyle = s.fly.energy > 0.3 ? "#22c55e" : "#f59e0b";
  g.lineWidth = 3;
  g.beginPath(); g.arc(fx, fy, 14, 0, Math.PI * 2 * Math.max(0, s.fly.energy)); g.stroke();
}
function drawCurve(s) {
  const c = $("curve");
  const g = c.getContext("2d");
  const w = c.width, h = c.height;
  g.clearRect(0, 0, w, h);
  const curve = s.stats.curve || [];
  if (!curve.length) return;
  const max = Math.max(1e-6, ...curve);
  g.strokeStyle = "#22c55e"; g.lineWidth = 2;
  g.beginPath();
  curve.forEach((v, i) => {
    const x = (i / Math.max(1, curve.length - 1)) * (w - 8) + 4, y = h - 6 - (v / max) * (h - 12);
    i ? g.lineTo(x, y) : g.moveTo(x, y);
  });
  g.stroke();
  g.fillStyle = "#7b86a3"; g.font = "10px monospace";
  g.fillText(`max ${max.toFixed(3)}`, 6, 12);
}
// --- spike raster --------------------------------------------------------
const GROUP_COLORS = {
  sensory: "#38bdf8", kenyon: "#6d5ae0", mbon: "#22c55e", dan: "#f59e0b",
  apl: "#ef4444", heading: "#f472b6", motor: "#d8e2f0",
};
function drawRaster(r) {
  const c = $("raster");
  const g = c.getContext("2d");
  const w = c.width, h = c.height;
  g.clearRect(0, 0, w, h);
  const groups = r.groups || [], rows = r.rows || [];
  const neurons = Math.max(1, r.neurons || 105);
  const xw = w / neurons;
  for (const grp of groups) {
    const x0 = grp.start * xw;
    g.fillStyle = "rgba(255,255,255,0.03)";
    g.fillRect(x0, 0, grp.count * xw, h);
    g.fillStyle = GROUP_COLORS[grp.name] || "#7b86a3";
    g.fillRect(x0, 0, Math.max(1, grp.count * xw), 2);
  }
  const yh = h / Math.max(1, rows.length);
  rows.forEach((active, row) => {
    const y = row * yh;
    for (const i of active) {
      const grp = groups.find((q) => i >= q.start && i < q.start + q.count);
      g.fillStyle = (grp && GROUP_COLORS[grp.name]) || "#d8e2f0";
      g.fillRect(i * xw, y, Math.max(1, xw), Math.max(1, yh));
    }
  });
}
// --- wasm brain ----------------------------------------------------------
const wasm = { exports: null, seed: null };
const decoder = new TextDecoder();
async function loadWasm() {
  try {
    const res = await fetch("/fruttyfly_wasm.wasm", { cache: "no-store" });
    if (!res.ok) throw new Error(`HTTP ${res.status} - run cargo xtask wasm`);
    const { instance } = await WebAssembly.instantiateStreaming(res, {});
    wasm.exports = instance.exports;
    $("wasm-status").textContent = "loaded";
  } catch (e) {
    $("wasm-status").textContent = `unavailable (${e.message}) - server brain only`;
  }
}
function wasmInit(seed) {
  if (!wasm.exports) return false;
  wasm.exports.ff_init(seed >>> 0);
  wasm.seed = seed;
  return true;
}
// Step the wasm brain and read its state back through the raw ABI.
function wasmStep(n) {
  if (!wasm.exports) return null;
  const last = wasm.exports.ff_step(n);
  const ptr = wasm.exports.ff_state_json();
  const len = wasm.exports.ff_state_len();
  const text = decoder.decode(new Uint8Array(wasm.exports.memory.buffer, ptr, len));
  return { last, state: JSON.parse(text) };
}
function renderWasm(r, s) {
  if (!r || !r.state || !r.state.ok) return;
  $("wasm-tick").textContent = r.state.tick;
  $("wasm-meals").textContent = r.state.meals;
  $("wasm-afford").textContent = r.state.affordance;
  $("wasm-server").textContent = s ? s.tick : "-";
  if (s) {
    const dt = s.tick - r.state.tick, dp = Math.hypot(s.fly.x - r.state.x, s.fly.y - r.state.y);
    $("wasm-verdict").textContent = `delta tick ${dt} - pos ${dp.toExponential(2)}`;
  }
}
// --- panels --------------------------------------------------------------
function renderState(s) {
  state.last = s;
  const slow = Date.now() - (state.slowTs || 0) > 1000;
  $("kpi-tick").textContent = s.tick;
  $("kpi-reward").textContent = fmt(s.stats.total_reward, 3);
  $("kpi-meals").textContent = s.stats.meals;
  $("kpi-hub").textContent = s.hub.replace(/^https?:\/\//, "");
  const auto = s.auto_ticks_per_sec || 0;
  $("btn-auto").textContent = auto > 0 ? `Auto ${auto}/s ON` : "Auto life";
  $("btn-auto").classList.toggle("good", auto > 0);
  const learning = s.learning.enabled !== false;
  $("btn-learning").textContent = learning ? "Learning on" : "Learning frozen";
  $("btn-learning").classList.toggle("good", learning);
  const slider = $("auto-rate");
  if (document.activeElement !== slider) slider.value = auto;
  $("auto-rate-val").textContent = auto;
  $("br-neurons").textContent = s.brain.neurons;
  $("br-edges").textContent = s.brain.edges;
  $("br-plastic").textContent = s.brain.plastic;
  $("br-kc").textContent = s.brain.kc_active;
  $("br-spikes").textContent = s.brain.spikes;
  $("br-da").textContent = fmt(s.learning.dopamine, 3);
  $("br-w").textContent = `${fmt(s.learning.kc_mbon_min)} .. ${fmt(s.learning.kc_mbon_max)} (mean ${fmt(s.learning.kc_mbon_mean)})`;
  if (slow) {
    state.slowTs = Date.now();
    const policy = $("policy");
    policy.innerHTML = "";
    for (const arm of s.policy.arms) {
      const row = document.createElement("div"), pct = Math.max(0, Math.min(1, arm.prob)) * 100;
      row.innerHTML =
        `<div class="bar"><i style="width:${pct}%"></i><span>${arm.affordance} - v ${fmt(arm.value)} - n ${arm.count} - p ${fmt(arm.prob)}</span></div>`;
      row.style.cursor = "pointer";
      row.title = `force ${arm.affordance} and reinforce +0.5`;
      row.onclick = async () => {
        await postJson("/api/lab/affordance", { affordance: arm.affordance, reward: 0.5 });
        await refreshState();
      };
      policy.appendChild(row);
    }
    $("policy-eps").textContent = fmt(s.policy.epsilon, 3);
  }
  drawArena(s);
  drawCurve(s);
  renderMeshBrain(s.mesh);
  if (wasm.exports && wasm.seed !== s.seed) wasmInit(s.seed);
}
// Mesh brain: toggle state, honest latency counters and the stop latch.
function renderMeshBrain(m) {
  if (!m) return;
  $("mb-status").textContent = m.enabled ? "on" : "off";
  $("btn-mesh").classList.toggle("good", !!m.enabled);
  $("mb-latency").textContent = m.last_wall_ms ? Math.round(m.last_wall_ms) : "-";
  $("mb-rate").textContent = m.ticks_per_sec ? m.ticks_per_sec.toFixed(3) : "-";
  $("mb-budget").textContent = m.budget_ms;
  $("mb-rounds").textContent = m.rounds;
  $("mb-ok").textContent = m.ok;
  $("mb-over").textContent = m.overruns;
  $("mb-mean").textContent = m.mean_wall_ms ? Math.round(m.mean_wall_ms) : "-";
  $("mb-stop").textContent = m.stopped_reason ? `stopped: ${m.stopped_reason}` : "no stop";
}
async function refreshState() {
  try { renderState(await getJson("/api/lab/state")); } catch (e) { console.error(e); }
}
function appendConsole(line) {
  if (!line || typeof line.seq !== "number" || line.seq <= state.consoleCursor) return;
  state.consoleCursor = line.seq;
  const box = $("console"), div = document.createElement("div");
  div.className = `lv-${line.level}`; div.textContent = `[${line.tick}] ${line.msg}`;
  box.appendChild(div);
  while (box.childNodes.length > 300) box.removeChild(box.firstChild);
  box.scrollTop = box.scrollHeight;
}
// SSE is the live path; the poll below is the fallback while the stream is down.
function connectConsoleStream() {
  if (!window.EventSource) return;
  const es = new EventSource(withToken("/api/lab/console/stream"));
  es.addEventListener("console", (ev) => {
    try { appendConsole(JSON.parse(ev.data)); } catch (e) { console.error(e); }
  });
  es.onopen = () => { state.sseOpen = true; };
  es.onerror = () => { state.sseOpen = false; };
}
async function refreshConsole() {
  if (state.sseOpen) return;
  try { const v = await getJson(`/api/lab/console?since=${state.consoleCursor}`); if (!v.ok) return; for (const line of v.lines) appendConsole(line); } catch (e) { console.error(e); }
}
async function refreshRaster() {
  try { drawRaster(await getJson("/api/lab/raster?limit=120")); } catch (e) { console.error(e); }
}
async function refreshMesh() {
  try {
    const m = await getJson("/api/lab/mesh");
    const box = $("mesh");
    if (!m.ok) {
      box.innerHTML = `<span class="muted">hub ${m.hub} unreachable - fly keeps living locally (${m.error})</span>`; $("load").innerHTML = '<span class="muted">host load unavailable (hub down)</span>';
      $("placement").textContent = `placement: hub ${m.hub} unreachable - local brain only`;
      return;
    }
    renderLoad(m);
    const placement = (m.placement || [])
      .map(
        (p) =>
          `<div class="peer"><span>${p.name} (${p.count})</span><span>${p.peer_id == null ? "local brain" : "#" + p.peer_id}</span></div>`
      )
      .join("");
    $("placement").innerHTML =
      `<div>placement - neurons to peers</div>${placement || '<div class="muted">no populations</div>'}`;
    const peers = (m.peers || [])
      .map(
        (p) =>
          `<div class="peer"><span><i class="dot ${p.ready ? "ready" : p.alive ? "alive" : ""}"></i>#${p.peer_id} ${p.device_class}</span><span>${p.adapter || "-"} - ${p.age_secs}s</span></div>`
      )
      .join("");
    box.innerHTML =
      `<div>hub ${m.hub}</div><div>alive ${m.alive} - ready ${m.ready_alive} - queued ${m.queued} - claimed ${m.claimed} - done ${m.done} - failed ${m.failed}</div>${peers || '<div class="muted">no peers</div>'}`;
  } catch (e) {
    $("mesh").textContent = String(e);
  }
}

function loadBar(label, pct, extra) {
  const p = Math.max(0, Math.min(100, pct || 0));
  return `<div style="margin:3px 0"><div style="font-size:10px">${label} ${p.toFixed(0)}% ${extra || ""}</div><div class="bar"><i style="width:${p}%"></i></div></div>`;
}
function renderLoad(m) {
  const s = m.sys, box = $("load");
  if (!s) { box.innerHTML = '<span class="muted">host load unavailable (hub down)</span>'; return; }
  const caps = (m.capability || []).filter((c) => c.alive).map((c) =>
    `<div class="peer"><span><i class="dot alive"></i>#${c.peer_id} ${c.device_class}</span><span>${fmt(c.mflops_max, 1)} MF - ${c.claimed_now}/${c.concurrent_limit}${c.within_quota ? "" : " - quota"}</span></div>`
  ).join("");
  box.innerHTML = loadBar("hub cpu", s.cpu_pct) + loadBar("hub ram", s.ram_load_pct, `${(s.ram_used_mb / 1024).toFixed(1)}/${(s.ram_total_mb / 1024).toFixed(1)} GiB`) +
    loadBar("hub disk", s.disk_used_pct, `${fmt(s.disk_free_gb, 1)} GiB free`) +
    `<div style="margin-bottom:4px">cluster ${s.mesh_alive} alive - ${s.mesh_cores_alive} cores - ${s.mesh_device_gb_alive} GiB device</div>` + (caps || '<div class="muted">no alive peers</div>');
}
// --- controls ------------------------------------------------------------
function say(msg) {
  $("action").textContent = msg;
}
async function tick(n) {
  const v = await postJson("/api/lab/tick", { steps: n });
  const last = v.last || {};
  say(`ticked ${v.ticks} -> t${last.tick} - reward ${fmt(last.reward, 3)} - afford ${last.affordance || "-"}`);
  await refreshState();
  await refreshConsole();
}
$("btn-auto").onclick = async () => {
  const on = state.last && state.last.auto_ticks_per_sec > 0;
  const v = await postJson("/api/lab/auto", { ticks_per_sec: on ? 0 : 20 });
  say(v.auto_ticks_per_sec > 0 ? `auto life on - ${v.auto_ticks_per_sec} ticks/s` : "auto life off");
  await refreshState();
};
$("auto-rate").oninput = () => { $("auto-rate-val").textContent = $("auto-rate").value; };
$("auto-rate").onchange = async () => {
  const v = await postJson("/api/lab/auto", { ticks_per_sec: parseInt($("auto-rate").value, 10) || 0 });
  say(v.auto_ticks_per_sec > 0 ? `speed ${v.auto_ticks_per_sec}/s` : "auto life off");
  await refreshState();
};
$("btn-tick").onclick = () => tick(1);
$("btn-tick50").onclick = () => tick(50);
$("btn-train").onclick = async () => {
  const v = await postJson("/api/lab/train", { ticks: 200 });
  const ep = v.episode || {};
  say(`train ${ep.ticks} ticks - reward ${fmt(ep.reward, 3)} - meals ${ep.meals} - best ${ep.best_affordance || "-"}`);
  await refreshState();
  await refreshConsole();
};
$("btn-sugar").onclick = async () => {
  const v = await postJson("/api/lab/stimulus", { reward: 0.5 });
  say(`sugar -> dopamine ${fmt(v.dopamine, 3)}`);
  await refreshState();
  await refreshConsole();
};
$("btn-term").onclick = async () => {
  const v = await postJson("/api/lab/terminal", { cmd: "cargo-check-core" });
  say(v.ok ? `sandbox ok - ${v.cmd}` : `sandbox failed - ${(v.tail || v.error || "").split("\n").pop()}`);
  await refreshState(); await refreshConsole();
};
$("btn-code").onclick = async () => {
  const btn = $("btn-code");
  if (btn.disabled) return;
  const label = btn.textContent;
  btn.disabled = true;
  btn.textContent = "Coding…";
  try {
    // 3 episodes: ~50 s instead of ~90 s for 5 (TUNING_RESEARCH R1).
    const v = await postJson("/api/lab/coding", { rounds: 10, episodes: 3 });
    const eps = v.episodes || [];
    const curve = eps.map((e) => e.rounds).join("→");
    const last = (v.rounds || []).slice(-1)[0] || {};
    const best = (v.policy || []).slice().sort((a, b) => b.value - a.value)[0] || {};
    say(`coding: ${eps.length} episodes [${curve} rounds] - last ${last.action || "-"} ${last.tests_passed ?? "?"}/${last.tests_total ?? "?"} tests - best ${best.affordance || "-"} v ${fmt(best.value)}`);
    const lines = [];
    eps.forEach((e, i) => lines.push(`E${i + 1}: ${e.rounds} rounds - ${e.tests_passed}/${e.tests_total} tests - reward ${fmt(e.reward_sum)}`));
    (v.rounds || []).forEach((r, i) => {
      lines.push(`  R${i + 1} ${r.action} ${r.reward >= 0 ? "+" : ""}${fmt(r.reward)} -> ${r.tests_passed}/${r.tests_total}`);
      if (r.diff) r.diff.split("\n").forEach((l) => lines.push(`    ${l}`));
    });
    state.codeHistory.unshift(...lines);
    state.codeHistory = state.codeHistory.slice(0, 200);
    $("code-history").replaceChildren(...state.codeHistory.map((l) => {
      const d = document.createElement("div");
      d.textContent = l;
      return d;
    }));
    await refreshState(); await refreshConsole();
  } catch (e) {
    say(`coding failed - ${e.message || e}`);
  } finally {
    btn.disabled = false;
    btn.textContent = label;
  }
};
$("btn-save").onclick = async () => { const v = await postJson("/api/lab/checkpoint", { action: "save" }); say(v.ok ? `saved t${v.tick}` : `save failed - ${v.error}`); };
$("btn-load").onclick = async () => { const v = await postJson("/api/lab/checkpoint", { action: "load" }); say(v.ok ? `loaded t${v.tick}` : `load failed - ${v.error}`); await refreshState(); await refreshConsole(); };
$("btn-reset").onclick = async () => {
  state.trail = [];
  state.consoleCursor = 0;
  $("console").innerHTML = "";
  const raw = $("reset-seed").value.trim();
  const v = await postJson("/api/lab/reset", raw === "" ? {} : { seed: Number(raw) });
  say(`reset - seed ${v.seed}`);
  await refreshState();
  await refreshConsole();
};
$("btn-learning").onclick = async () => {
  const enabled = !(state.last?.learning?.enabled ?? true);
  const v = await postJson("/api/lab/learning", { enabled });
  say(v.ok ? `learning ${v.enabled ? "on" : "frozen"}` : `learning failed - ${v.error}`);
  await refreshState();
  await refreshConsole();
};
async function runBench(kind) {
  const btn = $(kind === "learn" ? "btn-bench-learn" : "btn-bench-forage");
  if (btn.disabled) return;
  const label = btn.textContent;
  btn.disabled = true;
  btn.textContent = "Running…";
  try {
    const body = kind === "learn" ? { kind, seeds: 1, ticks: 300 } : { kind, seeds: 1, episodes: 2, ticks: 300 };
    const v = await postJson("/api/lab/bench", body);
    if (!v.ok) { say(`bench failed - ${v.error}`); return; }
    const lines = [];
    if (v.kind === "learn") {
      const b = v.bench;
      lines.push(`learn: trained ${fmt(b.trained_reward)} vs frozen ${fmt(b.control_reward)} reward - meals ${b.trained_meals}/${b.control_meals} - drift ${fmt(b.trained_weight_drift)}/${fmt(b.control_weight_drift)}`);
      lines.push(`verdict: ${b.verdict}`);
    } else {
      for (const r of v.bench.rows) lines.push(`food ${r.food}: learned ${fmt(r.trained_reward)} frozen ${fmt(r.frozen_reward)} random ${fmt(r.random_reward)} -> ${r.verdict}`);
    }
    $("bench-out").replaceChildren(...lines.map((l) => {
      const d = document.createElement("div");
      d.textContent = l;
      return d;
    }));
  } catch (e) {
    say(`bench failed - ${e.message || e}`);
  } finally {
    btn.disabled = false;
    btn.textContent = label;
  }
}
$("btn-bench-learn").onclick = () => runBench("learn");
$("btn-bench-forage").onclick = () => runBench("foraging");
$("btn-conn-export").onclick = async () => {
  const v = await getJson("/api/lab/connectome");
  if (!v.ok) { say(`export failed - ${v.error}`); return; }
  $("conn-json").value = JSON.stringify(v.connectome, null, 2);
  $("conn-out").textContent = `exported ${v.neurons} neurons, ${v.edges} edges`;
};
$("btn-conn-validate").onclick = async () => {
  const text = $("conn-json").value.trim();
  if (!text) { say("nothing to validate - export or paste a ConnectomeConfig JSON"); return; }
  let cfg;
  try { cfg = JSON.parse(text); } catch (e) { $("conn-out").textContent = `invalid JSON - ${e.message}`; return; }
  const v = await postJson("/api/lab/connectome/validate", cfg);
  $("conn-out").textContent = v.ok
    ? `valid ConnectomeConfig - ${v.neurons} neurons, ${v.edges} edges`
    : `invalid - ${v.error}`;
};
$("btn-cp-export").onclick = async () => {
  const v = await getJson("/api/lab/checkpoint");
  if (!v.ok) { say(`checkpoint export failed - ${v.error}`); return; }
  $("cp-json").value = JSON.stringify(v.checkpoint);
  $("cp-out").textContent = `exported seed ${v.seed} t${v.tick}`;
};
$("btn-cp-import").onclick = async () => {
  const text = $("cp-json").value.trim();
  if (!text) { say("nothing to import - export or paste a checkpoint JSON"); return; }
  let cp;
  try { cp = JSON.parse(text); } catch (e) { $("cp-out").textContent = `invalid JSON - ${e.message}`; return; }
  const v = await postJson("/api/lab/checkpoint/import", cp);
  $("cp-out").textContent = v.ok ? `imported seed ${v.seed} t${v.tick}` : `import failed - ${v.error}`;
  if (v.ok) { state.trail = []; await refreshState(); await refreshConsole(); }
};
$("btn-wasm50").onclick = () => renderWasm(wasmStep(50), state.last);
$("btn-wasm-train").onclick = () => {
  if (!wasm.exports) return;
  const reward = wasm.exports.ff_train(100);
  renderWasm(wasmStep(0), state.last);
  say(`wasm train 100 -> reward ${fmt(reward, 3)}`);
};
$("btn-wasm-sync").onclick = async () => {
  const s = state.last || (await getJson("/api/lab/state"));
  wasmInit(s.seed);
  // Same seed + same tick count = the same deterministic state.
  renderWasm(wasmStep(s.tick), s);
};
$("btn-wasm-verify").onclick = async () => {
  if (!state.last) return;
  // Auto life would keep ticking the server while we compare; pause it.
  if (state.last.auto_ticks_per_sec > 0) await postJson("/api/lab/auto", { ticks_per_sec: 0 });
  const before = await getJson("/api/lab/state");
  renderState(before);
  const wasmNow = wasmStep(0).state.tick;
  if (wasmNow !== before.tick) {
    say(`wasm at t${wasmNow}, server at t${before.tick} - press Sync to server first`);
    return;
  }
  const r = wasmStep(50);
  await postJson("/api/lab/tick", { steps: 50 });
  const after = await getJson("/api/lab/state");
  renderState(after);
  renderWasm(r, after);
  say(`wasm verify: wasm tick ${r.state.tick}, server tick ${after.tick}, pos diff ${Math.hypot(after.fly.x - r.state.x, after.fly.y - r.state.y).toExponential(2)}`);
};
// --- mesh brain ----------------------------------------------------------
$("btn-mesh").onclick = async () => {
  const on = !!(state.last && state.last.mesh && state.last.mesh.enabled);
  const v = await postJson("/api/lab/mesh", { enabled: !on });
  say(`mesh brain ${v.mesh.enabled ? "on" : "off"} - budget ${v.mesh.budget_ms} ms`);
  await refreshState();
};
$("btn-mesh-tick").onclick = async () => {
  const btn = $("btn-mesh-tick");
  btn.disabled = true;
  $("mb-action").textContent = "mesh round in flight - the fly waits for the peers (seconds)";
  try {
    const v = await postJson("/api/lab/mesh/tick", {});
    if (v.mode === "mesh") {
      $("mb-action").textContent = `mesh tick t${v.tick.tick} in ${Math.round(v.mesh.last_wall_ms)} ms (${v.mesh.ticks_per_sec.toFixed(3)} ticks/s) - local_err ${(v.local_err || 0).toExponential(2)}`;
    } else if (v.mode === "stale") {
      $("mb-action").textContent = "round was stale (the fly moved) - discarded";
    } else {
      $("mb-action").textContent = `local tick - ${v.reason || "mesh off"}`;
    }
  } catch (e) {
    $("mb-action").textContent = String(e);
  } finally {
    btn.disabled = false;
    await refreshState();
  }
};
// --- loop ----------------------------------------------------------------
async function pollState() {
  await refreshState(); const rate = state.last && state.last.auto_ticks_per_sec;
  setTimeout(pollState, rate > 0 ? (rate >= 50 ? 50 : 100) : 1000);
}
setInterval(() => { fps.value = fps.frames; fps.frames = 0; $("fps").textContent = fps.value; }, 1000);
refreshConsole();
refreshMesh();
refreshRaster();
loadWasm();
connectConsoleStream();
pollState();
setInterval(refreshConsole, 1000);
setInterval(refreshMesh, 5000);
setInterval(refreshRaster, 1000);

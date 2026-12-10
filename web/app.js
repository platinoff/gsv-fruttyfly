// Fruttyfly Lab glue: poll JSON from the Rust lab, draw, post commands.
// No framework, no build step - the wasm brain build is served separately.
"use strict";

const $ = (id) => document.getElementById(id);
const state = { last: null, consoleCursor: 0, trail: [] };

async function getJson(url) {
  const res = await fetch(url, { cache: "no-store" });
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  return res.json();
}

async function postJson(url, body) {
  const res = await fetch(url, {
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
    g.beginPath(); g.moveTo(p, 0); g.lineTo(p, h); g.stroke();
    g.beginPath(); g.moveTo(0, p); g.lineTo(w, p); g.stroke();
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

  // fly
  g.save();
  g.translate(fx, fy);
  g.rotate(-s.fly.heading);
  g.fillStyle = "#d8e2f0";
  g.beginPath(); g.moveTo(10, 0); g.lineTo(-6, 5); g.lineTo(-6, -5); g.closePath(); g.fill();
  g.fillStyle = "#6d5ae0";
  g.beginPath(); g.arc(0, 0, 3, 0, Math.PI * 2); g.fill();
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
  g.strokeStyle = "#22c55e";
  g.lineWidth = 2;
  g.beginPath();
  curve.forEach((v, i) => {
    const x = (i / Math.max(1, curve.length - 1)) * (w - 8) + 4;
    const y = h - 6 - (v / max) * (h - 12);
    i ? g.lineTo(x, y) : g.moveTo(x, y);
  });
  g.stroke();
  g.fillStyle = "#7b86a3";
  g.font = "10px monospace";
  g.fillText(`max ${max.toFixed(3)}`, 6, 12);
}

// --- panels --------------------------------------------------------------

function renderState(s) {
  state.last = s;
  $("kpi-tick").textContent = s.tick;
  $("kpi-reward").textContent = fmt(s.stats.total_reward, 3);
  $("kpi-meals").textContent = s.stats.meals;
  $("kpi-hub").textContent = s.hub.replace(/^https?:\/\//, "");

  $("br-neurons").textContent = s.brain.neurons;
  $("br-edges").textContent = s.brain.edges;
  $("br-plastic").textContent = s.brain.plastic;
  $("br-kc").textContent = s.brain.kc_active;
  $("br-spikes").textContent = s.brain.spikes;
  $("br-da").textContent = fmt(s.learning.dopamine, 3);
  $("br-w").textContent = `${fmt(s.learning.kc_mbon_min)} .. ${fmt(s.learning.kc_mbon_max)} (mean ${fmt(s.learning.kc_mbon_mean)})`;

  const policy = $("policy");
  policy.innerHTML = "";
  for (const arm of s.policy.arms) {
    const row = document.createElement("div");
    const pct = Math.max(0, Math.min(1, arm.prob)) * 100;
    row.innerHTML =
      `<div class="bar"><i style="width:${pct}%"></i><span>${arm.affordance} - v ${fmt(arm.value)} - n ${arm.count} - p ${fmt(arm.prob)}</span></div>`;
    policy.appendChild(row);
  }
  $("policy-eps").textContent = fmt(s.policy.epsilon, 3);

  drawArena(s);
  drawCurve(s);
}

async function refreshState() {
  try {
    renderState(await getJson("/api/lab/state"));
  } catch (e) {
    console.error(e);
  }
}

async function refreshConsole() {
  try {
    const v = await getJson(`/api/lab/console?since=${state.consoleCursor}`);
    if (!v.ok) return;
    state.consoleCursor = v.next;
    const box = $("console");
    for (const line of v.lines) {
      const div = document.createElement("div");
      div.className = `lv-${line.level}`;
      div.textContent = `[${line.tick}] ${line.msg}`;
      box.appendChild(div);
    }
    while (box.childNodes.length > 300) box.removeChild(box.firstChild);
    box.scrollTop = box.scrollHeight;
  } catch (e) {
    console.error(e);
  }
}

async function refreshMesh() {
  try {
    const m = await getJson("/api/lab/mesh");
    const box = $("mesh");
    if (!m.ok) {
      box.innerHTML = `<span class="muted">hub ${m.hub} unreachable - fly keeps living locally (${m.error})</span>`;
      return;
    }
    const peers = (m.peers || [])
      .map(
        (p) =>
          `<div class="peer"><span><i class="dot ${p.ready ? "ready" : p.alive ? "alive" : ""}"></i>#${p.peer_id} ${p.device_class}</span><span>${p.adapter || "-"} - ${p.age_secs}s</span></div>`
      )
      .join("");
    box.innerHTML =
      `<div>hub ${m.hub}</div><div>alive ${m.alive} - ready ${m.ready_alive} - queued ${m.queued} - done ${m.done} - failed ${m.failed}</div>${peers || '<div class="muted">no peers</div>'}`;
  } catch (e) {
    $("mesh").textContent = String(e);
  }
}

// --- controls ------------------------------------------------------------

async function tick(n) {
  await postJson("/api/lab/tick", { steps: n });
  await refreshState();
  await refreshConsole();
}

$("btn-tick").onclick = () => tick(1);
$("btn-tick50").onclick = () => tick(50);
$("btn-train").onclick = async () => {
  await postJson("/api/lab/train", { ticks: 200 });
  await refreshState();
  await refreshConsole();
};
$("btn-sugar").onclick = async () => {
  await postJson("/api/lab/stimulus", { reward: 0.5 });
  await refreshState();
  await refreshConsole();
};
$("btn-reset").onclick = async () => {
  state.trail = [];
  state.consoleCursor = 0;
  $("console").innerHTML = "";
  await postJson("/api/lab/reset", {});
  await refreshState();
  await refreshConsole();
};

// --- loop ----------------------------------------------------------------

refreshState();
refreshConsole();
refreshMesh();
setInterval(refreshState, 1000);
setInterval(refreshConsole, 1000);
setInterval(refreshMesh, 5000);

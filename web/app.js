// Plain JS + canvas. Connects to ?ws=<url> if given, else this host's /ws.
const params = new URLSearchParams(location.search);
const wsUrl = params.get("ws") || `${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/ws`;
const $ = (id) => document.getElementById(id);
let ws, pending, lastSnap, lastFrame = 0, wanted = null, wantedAt = 0;
const STALE_MS = 3000;

function setStatus(state, text) {
  $("status").dataset.state = state;
  $("status-text").textContent = text;
}

function setControls(on) {
  for (const m of ["live", "replay"]) $(m).disabled = !on;
}

function setStale(stale) {
  document.body.dataset.stale = String(stale);
}

function connect() {
  setStatus("wait", "Connecting…");
  setControls(false);
  ws = new WebSocket(wsUrl);
  ws.onopen = () => setControls(true);
  ws.onclose = () => {
    setControls(false); setStale(!!lastSnap); wanted = null;
    setStatus("down", "Disconnected, retrying…");
    setTimeout(connect, 2000);
  };
  ws.onmessage = (e) => { pending = JSON.parse(e.data); lastFrame = performance.now(); };
}
for (const mode of ["live", "replay"]) {
  $(mode).onclick = () => {
    if (!ws || ws.readyState !== 1 || (lastSnap && lastSnap.mode === mode)) return;
    wanted = mode; wantedAt = performance.now();
    setStatus("wait", `Switching to ${mode === "live" ? "Live" : "Replay"}…`);
    ws.send(JSON.stringify({ mode }));
  };
}

// Frames arrive ~10 times a second; an open socket with no frames is a stalled feed, not a live one.
setInterval(() => {
  if (!ws || ws.readyState !== 1 || !lastFrame) return;
  const age = performance.now() - lastFrame;
  if (age > STALE_MS) {
    setStale(true);
    setStatus("wait", `No update for ${Math.round(age / 1000)} s`);
  }
}, 1000);

const fmt = (v, d) => (v / 10 ** d).toFixed(d);
const num = (v, d = 0) => v.toLocaleString(undefined, { maximumFractionDigits: d, minimumFractionDigits: d });
const time = (ms) => {
  const t = new Date(ms);
  return t.toLocaleTimeString([], { hour12: false }) + "." + String(t.getMilliseconds()).padStart(3, "0");
};

// Depth rows: cumulative size from the touch, as a share of the larger side, drawn as a bar behind the row.
function levels(el, lv, side, pd, scale) {
  if (!lv.length) return rows(el, [], side === "bid" ? "No bids yet" : "No asks yet");
  let t = 0;
  const trs = lv.map(([p, q]) => {
    t += q;
    const tr = document.createElement("tr");
    tr.className = "lvl " + side;
    const bar = document.createElement("span");
    bar.className = "bar"; bar.style.width = (100 * t / scale).toFixed(1) + "%";
    const cells = side === "bid" ? [[num(q)], [fmt(p, pd), "buy"]] : [[fmt(p, pd), "sell"], [num(q)]];
    for (const [text, cls] of cells) { const td = document.createElement("td"); td.textContent = text; td.className = "num" + (cls ? " " + cls : ""); tr.append(td); }
    tr.firstChild.prepend(bar);
    return tr;
  });
  el.replaceChildren(...trs);
}

function rows(el, cells, empty) {
  if (!cells.length) {
    const tr = document.createElement("tr"), td = document.createElement("td");
    tr.className = "placeholder"; td.colSpan = el.closest("table").querySelectorAll("th").length; td.textContent = empty;
    tr.append(td); el.replaceChildren(tr); return;
  }
  el.replaceChildren(...cells.map((c) => {
    const tr = document.createElement("tr");
    for (const [text, cls] of c) { const td = document.createElement("td"); td.textContent = text; td.className = "num" + (cls ? " " + cls : ""); tr.append(td); }
    return tr;
  }));
}

// Canvas is sized only when its box changes, not every frame.
const canvas = $("depth"), ctx = canvas.getContext("2d");
let W = 0, H = 0;
new ResizeObserver(() => {
  const dpr = devicePixelRatio || 1;
  W = canvas.clientWidth; H = canvas.clientHeight;
  canvas.width = W * dpr; canvas.height = H * dpr; ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  if (lastSnap) drawDepth(lastSnap);
}).observe(canvas);

const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

function niceStep(max, ticks) {
  const raw = max / ticks, p = 10 ** Math.floor(Math.log10(raw)), n = raw / p;
  return (n <= 1 ? 1 : n <= 2 ? 2 : n <= 5 ? 5 : 10) * p;
}

function drawDepth(s) {
  ctx.clearRect(0, 0, W, H);
  const { bids, asks } = s.kraken;
  $("depth-empty").hidden = bids.length > 0 && asks.length > 0;
  if (!bids.length || !asks.length) { $("depth-meta").textContent = ""; return; }
  const pd = s.price_decimals, qd = s.qty_decimals;
  const cum = (lv) => { let t = 0; return lv.map(([p, q]) => [p, (t += q)]); };
  const b = cum(bids), a = cum(asks);
  const mid = (bids[0][0] + asks[0][0]) / 2;
  // Symmetric price range around mid so both sides read at the same scale.
  const half = Math.max(mid - b[b.length - 1][0], a[a.length - 1][0] - mid);
  const lo = mid - half, hi = mid + half;
  const maxQ = Math.max(b[b.length - 1][1], a[a.length - 1][1]) / 10 ** qd;
  const step = niceStep(maxQ, 4), top = Math.ceil(maxQ / step) * step;
  const L = 52, R = 12, T = 12, B = 26;
  const x = (p) => L + ((p - lo) / (hi - lo)) * (W - L - R);
  const y = (q) => H - B - (q / 10 ** qd / top) * (H - T - B);

  ctx.font = `11px ${css("--mono")}`; ctx.fillStyle = css("--dim"); ctx.strokeStyle = css("--line-soft"); ctx.lineWidth = 1;
  ctx.textAlign = "right"; ctx.textBaseline = "middle";
  for (let v = 0; v <= top + 1e-12; v += step) {
    const yy = Math.round(H - B - (v / top) * (H - T - B)) + 0.5;
    ctx.beginPath(); ctx.moveTo(L, yy); ctx.lineTo(W - R, yy); ctx.stroke();
    ctx.fillText(v.toFixed(step < 1 ? 2 : 0), L - 8, yy);
  }
  ctx.save(); ctx.translate(12, T + (H - T - B) / 2); ctx.rotate(-Math.PI / 2); ctx.textAlign = "center";
  ctx.fillText("BTC", 0, 0); ctx.restore();

  const area = (pts, color) => {
    ctx.beginPath(); ctx.moveTo(x(pts[0][0]), y(0));
    let prevQ = 0;
    for (const [p, q] of pts) { ctx.lineTo(x(p), y(prevQ)); ctx.lineTo(x(p), y(q)); prevQ = q; }
    ctx.lineTo(x(pts[pts.length - 1][0]), y(0)); ctx.closePath();
    ctx.fillStyle = color + "2e"; ctx.fill(); ctx.strokeStyle = color; ctx.lineWidth = 1.5; ctx.stroke();
  };
  area(b, css("--bid"));
  area(a, css("--ask"));

  // Mid line and price labels.
  ctx.strokeStyle = css("--faint"); ctx.setLineDash([3, 3]); ctx.lineWidth = 1;
  ctx.beginPath(); ctx.moveTo(Math.round(x(mid)) + 0.5, T); ctx.lineTo(Math.round(x(mid)) + 0.5, H - B); ctx.stroke(); ctx.setLineDash([]);
  ctx.fillStyle = css("--dim"); ctx.textBaseline = "alphabetic";
  ctx.textAlign = "left"; ctx.fillText(fmt(lo, pd), L, H - 8);
  ctx.textAlign = "right"; ctx.fillText(fmt(hi, pd), W - R, H - 8);
  ctx.textAlign = "center"; ctx.fillStyle = css("--text"); ctx.fillText(`mid ${(mid / 10 ** pd).toFixed(pd + 1)}`, x(mid), H - 8);
  $("depth-meta").textContent = `bid ${fmt(bids[0][0], pd)} · ask ${fmt(asks[0][0], pd)} · spread ${fmt(asks[0][0] - bids[0][0], pd)} USD`;
}

function render() {
  requestAnimationFrame(render);
  if (!pending) return;
  const s = (lastSnap = pending); pending = null;
  setStale(false);
  // Keep "Switching…" until frames from the requested mode arrive, for at most 5 s.
  if (wanted && (wanted === s.mode || performance.now() - wantedAt > 5000)) wanted = null;
  if (!wanted) setStatus("ok", s.mode === "live" ? "Live · streaming" : "Replay · 5-min recording, looped");
  for (const m of ["live", "replay"]) $(m).setAttribute("aria-pressed", String(s.mode === m));
  const st = s.stats, pd = s.price_decimals;
  $("ops").textContent = num(st.ops_per_sec);
  $("p50").textContent = num(st.p50_us, 2);
  $("p99").textContent = num(st.p99_us, 2);
  $("p999").textContent = num(st.p999_us, 2);
  $("orders").textContent = num(st.orders);
  $("checks").textContent = num(st.checksums);
  $("mism").textContent = num(st.mismatches);
  $("mism-tile").dataset.bad = String(st.mismatches > 0);
  drawDepth(s);
  const eb = s.engine.bids.slice(0, 12), ea = s.engine.asks.slice(0, 12);
  const sum = (lv) => lv.reduce((t, [, q]) => t + q, 0);
  const scale = Math.max(sum(eb), sum(ea), 1);
  levels($("ebids"), eb, "bid", pd, scale);
  levels($("easks"), ea, "ask", pd, scale);
  $("espread").textContent = eb.length && ea.length ? `spread ${fmt(ea[0][0] - eb[0][0], pd)} USD` : "";
  rows($("tape"), s.tape.slice(0, 20).map((t) => [
    [time(t.t_ms)], [t.side === "buy" ? "Buy" : "Sell", t.side], [fmt(t.price, pd), t.side], [num(t.qty)],
  ]), "No trades yet");
}
connect();
render();

// Plain JS + canvas. Connects to ?ws=<url> if given (for GitHub Pages), else this host's /ws.
const params = new URLSearchParams(location.search);
const wsUrl = params.get("ws") || `${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/ws`;
const $ = (id) => document.getElementById(id);
let ws, last;

function connect() {
  ws = new WebSocket(wsUrl);
  ws.onopen = () => ($("status").textContent = "connected");
  ws.onclose = () => { $("status").textContent = "disconnected, retrying…"; setTimeout(connect, 2000); };
  ws.onmessage = (e) => { last = JSON.parse(e.data); };
}
for (const mode of ["live", "replay"]) {
  $(mode).onclick = () => ws && ws.readyState === 1 && ws.send(JSON.stringify({ mode }));
}

const fmt = (v, d) => (v / 10 ** d).toFixed(d);
const num = (v, d = 0) => v.toLocaleString(undefined, { maximumFractionDigits: d, minimumFractionDigits: d });

function rows(el, cells) {
  el.replaceChildren(...cells.map((c) => {
    const tr = document.createElement("tr");
    for (const [text, cls] of c) { const td = document.createElement("td"); td.textContent = text; if (cls) td.className = cls; tr.append(td); }
    return tr;
  }));
}

function drawDepth(s) {
  const c = $("depth"), ctx = c.getContext("2d"), dpr = devicePixelRatio || 1;
  const W = c.clientWidth, H = c.clientHeight;
  c.width = W * dpr; c.height = H * dpr; ctx.scale(dpr, dpr);
  ctx.clearRect(0, 0, W, H);
  const { bids, asks } = s.kraken;
  if (!bids.length || !asks.length) return;
  const cum = (lv) => { let t = 0; return lv.map(([p, q]) => [p, (t += q)]); };
  const b = cum(bids), a = cum(asks);
  const lo = b[b.length - 1][0], hi = a[a.length - 1][0];
  const maxQ = Math.max(b[b.length - 1][1], a[a.length - 1][1]);
  const pad = 28, x = (p) => pad + ((p - lo) / (hi - lo || 1)) * (W - 2 * pad), y = (q) => H - pad - (q / maxQ) * (H - 2 * pad);
  const area = (pts, color) => {
    ctx.beginPath(); ctx.moveTo(x(pts[0][0]), y(0));
    for (const [p, q] of pts) { ctx.lineTo(x(p), y(q)); }
    ctx.lineTo(x(pts[pts.length - 1][0]), y(0)); ctx.closePath();
    ctx.fillStyle = color + "33"; ctx.fill(); ctx.strokeStyle = color; ctx.lineWidth = 1.5; ctx.stroke();
  };
  const css = getComputedStyle(document.body);
  area(b, css.getPropertyValue("--bid").trim());
  area(a, css.getPropertyValue("--ask").trim());
  ctx.fillStyle = css.getPropertyValue("--dim").trim(); ctx.font = "12px ui-monospace, monospace";
  const d = s.price_decimals;
  ctx.fillText(fmt(lo, d), pad, H - 8);
  ctx.textAlign = "right"; ctx.fillText(fmt(hi, d), W - pad, H - 8);
  ctx.textAlign = "center"; ctx.fillText(`bid ${fmt(bids[0][0], d)} · ask ${fmt(asks[0][0], d)}`, W / 2, 16);
}

function render() {
  requestAnimationFrame(render);
  if (!last) return;
  const s = last; last = null;
  for (const m of ["live", "replay"]) $(m).setAttribute("aria-pressed", String(s.mode === m));
  const st = s.stats, pd = s.price_decimals, qd = s.qty_decimals;
  $("ops").textContent = num(st.ops_per_sec);
  $("p50").textContent = num(st.p50_us, 3);
  $("p99").textContent = num(st.p99_us, 3);
  $("p999").textContent = num(st.p999_us, 3);
  $("orders").textContent = num(st.orders);
  $("checks").textContent = num(st.checksums);
  $("mism").textContent = num(st.mismatches);
  drawDepth(s);
  const top = (lv) => lv.slice(0, 12);
  rows($("ebids"), top(s.engine.bids).map(([p, q]) => [[num(q)], [fmt(p, pd), "buy"]]));
  rows($("easks"), top(s.engine.asks).map(([p, q]) => [[fmt(p, pd), "sell"], [num(q)]]));
  rows($("tape"), s.tape.slice(0, 20).map((t) => [
    [new Date(t.t_ms).toLocaleTimeString()], [t.side, t.side], [fmt(t.price, pd), t.side], [num(t.qty)],
  ]));
}
connect();
render();

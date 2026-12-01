const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { getCurrentWindow } = window.__TAURI__.window;

const PRESETS = [
  { label: "۲۵ / ۵", work: 25, breakMin: 5, longBreak: 15, cycles: 4 },
  { label: "۳۰ / ۵", work: 30, breakMin: 5, longBreak: 20, cycles: 4 },
  { label: "۴۵ / ۱۰", work: 45, breakMin: 10, longBreak: 25, cycles: 3 },
  { label: "۵۰ / ۱۰", work: 50, breakMin: 10, longBreak: 30, cycles: 2 },
];

const PERSIAN_DIGITS = ["۰", "۱", "۲", "۳", "۴", "۵", "۶", "۷", "۸", "۹"];
function toPersian(n) {
  return String(n).replace(/\d/g, (d) => PERSIAN_DIGITS[Number(d)]);
}

const el = {
  setupPanel: document.getElementById("setup-panel"),
  widgetPanel: document.getElementById("widget-panel"),
  lockPanel: document.getElementById("lock-panel"),
  lockCenter: document.getElementById("lock-center"),
  presets: document.getElementById("presets"),
  workBox: document.getElementById("work-box"),
  breakBox: document.getElementById("break-box"),
  longBox: document.getElementById("long-box"),
  cyclesBox: document.getElementById("cycles-box"),
  setupError: document.getElementById("setup-error"),
  startBtn: document.getElementById("start-btn"),
  closeBtn: document.getElementById("close-btn"),
  wDot: document.getElementById("w-dot"),
  wPhase: document.getElementById("w-phase"),
  wDots: document.getElementById("w-dots"),
  wClock: document.getElementById("w-clock"),
  wBar: document.getElementById("w-bar"),
  wHint: document.getElementById("w-hint"),
  pauseBtn: document.getElementById("pause-btn"),
  gearBtn: document.getElementById("gear-btn"),
  lPhase: document.getElementById("l-phase"),
  lClock: document.getElementById("l-clock"),
  lBar: document.getElementById("l-bar"),
  lDots: document.getElementById("l-dots"),
  lHint: document.getElementById("l-hint"),
};

let currentView = "setup";
let populatedSetup = false;

function renderDots(container, total, current, sizePx, accentColor) {
  container.innerHTML = "";
  const clampedSize = total > 8 && sizePx < 10 ? Math.max(4, Math.floor(62 / total)) : sizePx;
  for (let i = 1; i <= total; i++) {
    const dot = document.createElement("span");
    dot.className = "cycle-dot";
    dot.style.width = `${clampedSize}px`;
    dot.style.height = `${clampedSize}px`;
    if (i < current) {
      dot.style.background = accentColor;
      dot.style.opacity = "0.55";
    } else if (i === current) {
      dot.style.background = accentColor;
      dot.style.opacity = "1";
    } else {
      dot.style.background = "rgba(255, 255, 255, 0.2)";
      dot.style.opacity = "1";
    }
    container.appendChild(dot);
  }
}

function applySnapshot(snap) {
  const prevView = currentView;
  currentView = snap.view;

  el.setupPanel.classList.toggle("hidden", snap.view !== "setup");
  el.widgetPanel.classList.toggle("hidden", snap.view !== "work");
  el.lockPanel.classList.toggle("hidden", snap.view !== "rest");

  if (snap.view === "setup") {
    if (prevView !== "setup" || !populatedSetup) {
      el.workBox.value = String(snap.workMin);
      el.breakBox.value = String(snap.breakMin);
      el.longBox.value = String(snap.longMin);
      el.cyclesBox.value = String(snap.cycles);
      el.setupError.classList.add("hidden");
      el.setupError.textContent = "";
      populatedSetup = true;
      el.workBox.focus();
      el.workBox.select();
    }
    return;
  }

  populatedSetup = false;

  if (snap.view === "work") {
    const cycleText = `دورهٔ ${toPersian(snap.cycle)} از ${toPersian(snap.cycles)}`;
    if (snap.paused) {
      el.pauseBtn.textContent = "▶";
      el.pauseBtn.title = "ادامه (Space)";
      el.wDot.classList.add("paused");
      el.wClock.classList.add("paused");
      el.wPhase.textContent = `متوقف · ${cycleText}`;
      el.wHint.textContent = "برای ادامه، ▶ را بزن یا کلید Space";
    } else {
      el.pauseBtn.textContent = "⏸";
      el.pauseBtn.title = "توقف موقت (Space)";
      el.wDot.classList.remove("paused");
      el.wClock.classList.remove("paused");
      el.wPhase.textContent = `زمان کار · ${cycleText}`;
      el.wHint.textContent = "کارت را بکش تا جابه‌جا شود · ⏸ توقف · ⚙ تنظیمات";
    }
    el.wClock.textContent = snap.clockText;
    el.wBar.style.width = `${(snap.progress * 100).toFixed(2)}%`;
    renderDots(el.wDots, snap.cycles, snap.cycle, 8, "#5e9fe8");
    return;
  }

  if (snap.view === "rest") {
    el.lockPanel.style.background = `radial-gradient(ellipse 85% 90% at ${snap.primaryCenterPctX}% ${snap.primaryCenterPctY * 0.8}%, #163325 0%, #0c1712 100%)`;
    el.lockCenter.style.left = `${snap.primaryCenterPctX}%`;
    el.lockCenter.style.top = `${snap.primaryCenterPctY}%`;
    el.lPhase.textContent = `${snap.phaseLabel} · پس از دورهٔ ${toPersian(snap.cycle)} از ${toPersian(snap.cycles)}`;
    el.lClock.textContent = snap.clockText;
    el.lBar.style.width = `${(snap.progress * 100).toFixed(2)}%`;
    renderDots(el.lDots, snap.cycles, snap.cycle, 12, "#72bc8f");

    if (snap.skipWord) {
      el.lHint.textContent = `برای رد کردن استراحت، ${snap.skipWord} را تایپ کن · برای بستن برنامه، ${snap.unlockWord}`;
    } else {
      el.lHint.textContent = `برای بستن برنامه، ${snap.unlockWord} را تایپ کن`;
    }
  }
}

async function handleStartSession() {
  try {
    const snap = await invoke("start_session", {
      work: el.workBox.value,
      breakMin: el.breakBox.value,
      longBreak: el.longBox.value,
      cycles: el.cyclesBox.value,
    });
    el.setupError.classList.add("hidden");
    applySnapshot(snap);
  } catch (err) {
    el.setupError.textContent = String(err);
    el.setupError.classList.remove("hidden");
  }
}

function buildPresets() {
  el.presets.innerHTML = "";
  for (const p of PRESETS) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "chip-btn";
    btn.textContent = p.label;
    btn.addEventListener("click", () => {
      el.workBox.value = String(p.work);
      el.breakBox.value = String(p.breakMin);
      el.longBox.value = String(p.longBreak);
      el.cyclesBox.value = String(p.cycles);
      el.setupError.classList.add("hidden");
    });
    el.presets.appendChild(btn);
  }
}

function extractPhysicalKey(e) {
  // Prefer physical key code so `skip` and `unlock` work even on Persian keyboard layout.
  if (e.code && e.code.startsWith("Key") && e.code.length === 4) {
    return e.code.slice(3).toLowerCase();
  }
  if (e.code && e.code.startsWith("Digit") && e.code.length === 6) {
    return e.code.slice(5);
  }
  if (e.key && e.key.length === 1) {
    return e.key.toLowerCase();
  }
  return null;
}

document.addEventListener("mousedown", (e) => {
  if (e.button !== 0 || currentView === "rest") return;
  if (e.target.closest("button, input")) return;
  getCurrentWindow().startDragging().catch(() => {});
});

document.addEventListener("keydown", async (e) => {
  if (currentView === "setup") {
    if (e.key === "Enter") {
      e.preventDefault();
      await handleStartSession();
    }
    return;
  }

  if (currentView === "work" && e.code === "Space") {
    e.preventDefault();
    const snap = await invoke("toggle_pause");
    applySnapshot(snap);
    return;
  }

  const ch = extractPhysicalKey(e);
  if (ch) {
    e.preventDefault();
    await invoke("typed_key", { key: ch });
  }
});

el.startBtn.addEventListener("click", handleStartSession);
el.closeBtn.addEventListener("click", () => invoke("quit_app"));
el.pauseBtn.addEventListener("click", async () => {
  const snap = await invoke("toggle_pause");
  applySnapshot(snap);
});
el.gearBtn.addEventListener("click", async () => {
  const snap = await invoke("enter_setup");
  applySnapshot(snap);
});

window.addEventListener("DOMContentLoaded", async () => {
  buildPresets();
  await listen("state-updated", (event) => {
    applySnapshot(event.payload);
  });
  const snap = await invoke("init_window");
  applySnapshot(snap);
});

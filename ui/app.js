const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { getCurrentWindow } = window.__TAURI__.window;

const PRESETS = [
  { label: "۲۵ / ۵", work: 25, breakMin: 5, cycles: 4 },
  { label: "۳۰ / ۵", work: 30, breakMin: 5, cycles: 4 },
  { label: "۴۵ / ۱۰", work: 45, breakMin: 10, cycles: 3 },
  { label: "۵۰ / ۱۰", work: 50, breakMin: 10, cycles: 2 },
];

const PERSIAN_DIGITS = ["۰", "۱", "۲", "۳", "۴", "۵", "۶", "۷", "۸", "۹"];
function toPersian(n) {
  return String(n).replace(/\d/g, (d) => PERSIAN_DIGITS[Number(d)]);
}

const el = {
  setupPanel: document.getElementById("setup-panel"),
  widgetPanel: document.getElementById("widget-panel"),
  widgetCompact: document.getElementById("widget-compact"),
  widgetEditor: document.getElementById("widget-editor"),
  wChallengeBox: document.getElementById("w-challenge-box"),
  lockPanel: document.getElementById("lock-panel"),
  lockWallpaper: document.getElementById("lock-wallpaper"),
  lockCenter: document.getElementById("lock-center"),
  lChallengeBox: document.getElementById("l-challenge-box"),

  presets: document.getElementById("presets"),
  workBox: document.getElementById("work-box"),
  breakBox: document.getElementById("break-box"),
  cyclesBox: document.getElementById("cycles-box"),
  modeNormalBtn: document.getElementById("mode-normal-btn"),
  modeHardBtn: document.getElementById("mode-hard-btn"),
  hardChallengePicker: document.getElementById("hard-challenge-picker"),
  setupScale: document.getElementById("setup-scale"),
  setupScaleVal: document.getElementById("setup-scale-val"),
  setupOpacity: document.getElementById("setup-opacity"),
  setupOpacityVal: document.getElementById("setup-opacity-val"),
  setupBorderless: document.getElementById("setup-borderless"),
  setupClickThrough: document.getElementById("setup-click-through"),
  setupError: document.getElementById("setup-error"),
  startBtn: document.getElementById("start-btn"),
  closeBtn: document.getElementById("close-btn"),

  wDot: document.getElementById("w-dot"),
  wPhase: document.getElementById("w-phase"),
  wClock: document.getElementById("w-clock"),
  wPlus5Btn: document.getElementById("w-plus5-btn"),
  wBar: document.getElementById("w-bar"),
  pauseBtn: document.getElementById("pause-btn"),
  editBtn: document.getElementById("edit-btn"),
  wEmergencyBtn: document.getElementById("w-emergency-btn"),
  resizeGrip: document.getElementById("resize-grip"),

  editorTitle: document.getElementById("editor-title"),
  editorCloseBtn: document.getElementById("editor-close-btn"),
  edWarningBanner: document.getElementById("ed-warning-banner"),
  edWarningText: document.getElementById("ed-warning-text"),
  edPlus5Btn: document.getElementById("ed-plus5-btn"),
  liveTimeSection: document.getElementById("live-time-section"),
  edRemBox: document.getElementById("ed-rem-box"),
  edWorkBox: document.getElementById("ed-work-box"),
  edBreakBox: document.getElementById("ed-break-box"),
  edCyclesBox: document.getElementById("ed-cycles-box"),
  edError: document.getElementById("ed-error"),
  edApplyBtn: document.getElementById("ed-apply-btn"),
  wSkipBtn: document.getElementById("w-skip-btn"),
  stopBtn: document.getElementById("stop-btn"),
  edScale: document.getElementById("ed-scale"),
  edScaleVal: document.getElementById("ed-scale-val"),
  edOpacity: document.getElementById("ed-opacity"),
  edOpacityVal: document.getElementById("ed-opacity-val"),
  edBorderless: document.getElementById("ed-borderless"),
  edClickThrough: document.getElementById("ed-click-through"),

  lPhase: document.getElementById("l-phase"),
  lClock: document.getElementById("l-clock"),
  lBar: document.getElementById("l-bar"),
  lDots: document.getElementById("l-dots"),
  lControls: document.getElementById("l-controls"),
  lPauseBtn: document.getElementById("l-pause-btn"),
  lSkipBtn: document.getElementById("l-skip-btn"),
  lStopBtn: document.getElementById("l-stop-btn"),
  lEmergencyBtn: document.getElementById("l-emergency-btn"),
  lHint: document.getElementById("l-hint"),
};

const IS_SECONDARY = new URLSearchParams(window.location.search).get("secondary") === "1";

let lastSnap = null;
let selectedMode = "normal";
let selectedHardChallenge = "random_text";
let populatedSetup = false;
let populatedEditor = false;
let lastChallengeRenderKey = "";
let lastNonZeroOpacity = 0.96;
let secondaryWallpaperLoaded = false;

function renderDots(container, total, current, sizePx, accentColor) {
  container.innerHTML = "";
  for (let i = 1; i <= total; i++) {
    const dot = document.createElement("span");
    dot.className = "cycle-dot";
    dot.style.width = `${sizePx}px`;
    dot.style.height = `${sizePx}px`;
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

function updateSetupModeUI() {
  el.modeNormalBtn.classList.toggle("active", selectedMode === "normal");
  el.modeHardBtn.classList.toggle("active", selectedMode === "hard");
  el.modeHardBtn.classList.toggle("hard", selectedMode === "hard");
  el.hardChallengePicker.classList.toggle("hidden", selectedMode !== "hard");
  for (const btn of el.hardChallengePicker.querySelectorAll(".ch-chip")) {
    btn.classList.toggle("active", btn.dataset.challenge === selectedHardChallenge);
  }
}

function applyWidgetAppearance(snap) {
  if (snap.widgetOpacity > 0.02) {
    lastNonZeroOpacity = snap.widgetOpacity;
  }
  const isBorderless = snap.borderless || snap.widgetOpacity <= 0.02;
  el.widgetPanel.style.setProperty("--w-scale", String(snap.widgetScale));
  el.widgetPanel.style.setProperty("--w-bg-alpha", isBorderless ? "0" : String(snap.widgetOpacity));
  // Clock stays 100% opaque; only background/border fade.
  el.widgetPanel.style.opacity = "1";
  el.widgetPanel.classList.toggle("borderless", isBorderless && !snap.editorOpen && !snap.challenge.active);
  el.widgetPanel.classList.toggle("alt-active", snap.altHeld);
  el.widgetPanel.classList.toggle("pre-break", snap.preBreakWarning);
  el.widgetPanel.classList.toggle("editor-mode", snap.editorOpen);
  el.widgetPanel.classList.toggle("challenge-mode", snap.challenge.active);
}

async function refreshWallpaperIfNeeded() {
  try {
    const dataUrl = await invoke("get_wallpaper");
    if (dataUrl) {
      el.lockWallpaper.style.backgroundImage = `url("${dataUrl}")`;
      el.lockWallpaper.classList.add("has-image");
    } else {
      el.lockWallpaper.style.backgroundImage = "";
      el.lockWallpaper.classList.remove("has-image");
    }
  } catch {
    el.lockWallpaper.classList.remove("has-image");
  }
}

function renderChallengeInto(container, ch) {
  if (!ch.active) {
    container.classList.add("hidden");
    container.innerHTML = "";
    lastChallengeRenderKey = "";
    return;
  }
  container.classList.remove("hidden");

  const renderKey = `${ch.kind}|${ch.step}|${ch.prompt}|${ch.error || ""}`;
  if (renderKey === lastChallengeRenderKey) {
    const holdBar = container.querySelector(".hold-bar");
    const holdPct = container.querySelector(".hold-pct");
    if (holdBar) holdBar.style.width = `${(ch.holdProgress * 100).toFixed(1)}%`;
    if (holdPct) holdPct.textContent = `${Math.round(ch.holdProgress * 100)}%`;
    return;
  }
  lastChallengeRenderKey = renderKey;

  container.innerHTML = "";
  const title = document.createElement("div");
  title.className = "ch-title";
  title.textContent =
    ch.kind === "math"
      ? `چالش خروج اضطراری · مرحله ${toPersian(ch.step)} از ${toPersian(ch.totalSteps)}`
      : "چالش خروج اضطراری (Hard Mode)";
  container.appendChild(title);

  const prompt = document.createElement("div");
  prompt.className = "ch-prompt";
  prompt.textContent = ch.prompt;
  container.appendChild(prompt);

  if (ch.kind === "hold") {
    const track = document.createElement("div");
    track.className = "track w-track";
    const bar = document.createElement("div");
    bar.className = "bar hold-bar";
    bar.style.width = `${(ch.holdProgress * 100).toFixed(1)}%`;
    track.appendChild(bar);
    container.appendChild(track);

    const holdBtn = document.createElement("button");
    holdBtn.type = "button";
    holdBtn.className = "hold-btn";
    holdBtn.innerHTML = `نگه دار (${toPersian(ch.holdSecondsTotal)} ثانیه) · <span class="hold-pct">${Math.round(ch.holdProgress * 100)}%</span>`;
    holdBtn.addEventListener("pointerdown", () => invoke("start_hold_challenge"));
    const cancel = () => invoke("cancel_hold_challenge");
    holdBtn.addEventListener("pointerup", cancel);
    holdBtn.addEventListener("pointerleave", cancel);
    holdBtn.addEventListener("pointercancel", cancel);
    container.appendChild(holdBtn);
  } else {
    const input = document.createElement("input");
    input.type = "text";
    input.className = "ch-input";
    input.placeholder = ch.kind === "math" ? "جواب عددی را بنویس..." : "عبارت بالا را دقیق تایپ کن...";
    input.autocomplete = "off";
    input.spellcheck = false;
    input.addEventListener("paste", (e) => e.preventDefault());
    input.addEventListener("drop", (e) => e.preventDefault());
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        invoke("submit_hard_challenge", { answer: input.value });
      }
    });
    container.appendChild(input);
    setTimeout(() => input.focus(), 20);

    const submitBtn = document.createElement("button");
    submitBtn.type = "button";
    submitBtn.className = "accent-btn compact-btn";
    submitBtn.textContent = "بررسی و ادامه";
    submitBtn.addEventListener("click", () => {
      invoke("submit_hard_challenge", { answer: input.value });
    });
    container.appendChild(submitBtn);
  }

  if (ch.error) {
    const err = document.createElement("div");
    err.className = "setup-error";
    err.textContent = ch.error;
    container.appendChild(err);
  }

  const cancelBtn = document.createElement("button");
  cancelBtn.type = "button";
  cancelBtn.className = "chip-btn";
  cancelBtn.textContent = "انصراف و بازگشت";
  cancelBtn.addEventListener("click", () => invoke("close_hard_challenge"));
  container.appendChild(cancelBtn);
}

function applySnapshot(snap) {
  if (IS_SECONDARY) {
    el.setupPanel.classList.add("hidden");
    el.widgetPanel.classList.add("hidden");
    el.lockPanel.classList.remove("hidden");
    el.lockCenter.style.left = "50%";
    el.lockCenter.style.top = "50%";
    el.lControls.classList.add("hidden");
    el.lEmergencyBtn.classList.add("hidden");
    el.lHint.classList.add("hidden");
    el.lChallengeBox.classList.add("hidden");
    el.lPhase.textContent = `استراحت · دورهٔ ${toPersian(snap.cycle)} از ${toPersian(snap.cycles)}`;
    el.lClock.textContent = snap.clockText;
    el.lClock.classList.toggle("paused", snap.paused);
    el.lBar.style.width = `${(snap.progress * 100).toFixed(2)}%`;
    renderDots(el.lDots, snap.cycles, snap.cycle, 9, "#72bc8f");
    if (snap.view === "rest" && !secondaryWallpaperLoaded) {
      secondaryWallpaperLoaded = true;
      refreshWallpaperIfNeeded();
    } else if (snap.view !== "rest") {
      secondaryWallpaperLoaded = false;
    }
    return;
  }

  const prevView = lastSnap ? lastSnap.view : null;
  lastSnap = snap;

  el.setupPanel.classList.toggle("hidden", snap.view !== "setup");
  el.widgetPanel.classList.toggle("hidden", snap.view !== "work");
  el.lockPanel.classList.toggle("hidden", snap.view !== "rest");

  if (snap.view === "setup") {
    if (prevView !== "setup" || !populatedSetup) {
      el.workBox.value = String(snap.workMin);
      el.breakBox.value = String(snap.breakMin);
      el.cyclesBox.value = String(snap.cycles);
      selectedMode = snap.mode;
      selectedHardChallenge = snap.hardChallenge;
      updateSetupModeUI();

      el.setupScale.value = String(Math.round(snap.widgetScale * 100));
      el.setupScaleVal.textContent = `${Math.round(snap.widgetScale * 100)}%`;
      el.setupOpacity.value = String(Math.round(snap.widgetOpacity * 100));
      el.setupOpacityVal.textContent = `${Math.round(snap.widgetOpacity * 100)}%`;
      el.setupBorderless.checked = snap.borderless || snap.widgetOpacity <= 0.02;
      el.setupClickThrough.checked = snap.clickThrough;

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
    applyWidgetAppearance(snap);
    el.widgetCompact.classList.toggle("hidden", snap.editorOpen || snap.challenge.active);
    el.widgetEditor.classList.toggle("hidden", !snap.editorOpen || snap.challenge.active);
    renderChallengeInto(el.wChallengeBox, snap.challenge);

    const isHard = snap.mode === "hard";
    el.wSkipBtn.classList.toggle("hidden", isHard);
    el.wEmergencyBtn.classList.toggle("hidden", !isHard);
    el.editBtn.title = isHard ? "تنظیمات ظاهر ویجت" : "تنظیمات و ویرایش";

    const shortCycle = `${toPersian(snap.cycle)}/${toPersian(snap.cycles)}`;
    el.wDot.classList.toggle("paused", snap.paused);
    el.wDot.classList.toggle("warning", !snap.paused && snap.preBreakWarning);
    el.wDot.classList.toggle("hard", !snap.paused && !snap.preBreakWarning && isHard);

    el.wClock.classList.toggle("paused", snap.paused);
    el.wClock.textContent = snap.clockText;
    el.wBar.style.width = `${(snap.progress * 100).toFixed(2)}%`;
    el.wBar.classList.toggle("warning", snap.preBreakWarning);

    if (snap.paused) {
      el.pauseBtn.textContent = "▶";
      el.pauseBtn.title = "ادامه (Space)";
      el.wPhase.textContent = `متوقف ${shortCycle}`;
    } else {
      el.pauseBtn.textContent = "⏸";
      el.pauseBtn.title = "توقف موقت (Space)";
      el.wPhase.textContent = isHard ? `فوکوس ${shortCycle}` : `کار ${shortCycle}`;
    }

    el.wPlus5Btn.classList.toggle("hidden", !snap.preBreakWarning || isHard);

    if (snap.editorOpen) {
      el.liveTimeSection.classList.toggle("hidden", isHard);
      el.editorTitle.textContent = isHard
        ? `ظاهر ویجت · ${snap.clockText}`
        : `ویرایش و تنظیمات · ${snap.clockText}`;

      // Even inside the settings drawer, show a clear pre-break warning banner!
      el.edWarningBanner.classList.toggle("hidden", !snap.preBreakWarning);
      if (snap.preBreakWarning) {
        el.edWarningText.textContent = `⏳ ${toPersian(snap.remainingSecs)} ثانیه تا قفل استراحت!`;
        el.edPlus5Btn.classList.toggle("hidden", isHard);
      }

      if (!populatedEditor) {
        el.edRemBox.value = String(Math.max(1, Math.ceil(snap.remainingSecs / 60)));
        el.edWorkBox.value = String(snap.workMin);
        el.edBreakBox.value = String(snap.breakMin);
        el.edCyclesBox.value = String(snap.cycles);
        el.edError.classList.add("hidden");
        populatedEditor = true;
      }
      el.edScale.value = String(Math.round(snap.widgetScale * 100));
      el.edScaleVal.textContent = `${Math.round(snap.widgetScale * 100)}%`;
      el.edOpacity.value = String(Math.round(snap.widgetOpacity * 100));
      el.edOpacityVal.textContent = `${Math.round(snap.widgetOpacity * 100)}%`;
      el.edBorderless.checked = snap.borderless || snap.widgetOpacity <= 0.02;
      el.edClickThrough.checked = snap.clickThrough;
    } else {
      populatedEditor = false;
    }
    return;
  }

  populatedEditor = false;

  if (snap.view === "rest") {
    if (prevView !== "rest") {
      refreshWallpaperIfNeeded();
    }
    const isHard = snap.mode === "hard";
    el.lockCenter.style.left = "50%";
    el.lockCenter.style.top = "50%";
    el.lPhase.textContent = `استراحت · دورهٔ ${toPersian(snap.cycle)} از ${toPersian(snap.cycles)}`;
    el.lClock.textContent = snap.clockText;
    el.lClock.classList.toggle("paused", snap.paused);
    el.lBar.style.width = `${(snap.progress * 100).toFixed(2)}%`;
    renderDots(el.lDots, snap.cycles, snap.cycle, 9, "#72bc8f");

    el.lControls.classList.toggle("hidden", isHard);
    el.lEmergencyBtn.classList.toggle("hidden", !isHard);
    el.lPauseBtn.textContent = snap.paused ? "▶ ادامه استراحت" : "⏸ مکث استراحت";

    if (isHard) {
      el.lHint.textContent = `حالت سخت فعال است · خروج اضطراری: ${snap.unlockWord}`;
    } else if (snap.skipWord) {
      el.lHint.textContent = `رد کردن: ${snap.skipWord} · بستن: ${snap.unlockWord}`;
    } else {
      el.lHint.textContent = `بستن: ${snap.unlockWord}`;
    }

    renderChallengeInto(el.lChallengeBox, snap.challenge);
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
      el.cyclesBox.value = String(p.cycles);
      el.setupError.classList.add("hidden");
    });
    el.presets.appendChild(btn);
  }
}

async function handleStartSession() {
  try {
    const snap = await invoke("start_session", {
      work: el.workBox.value,
      breakMin: el.breakBox.value,
      cycles: el.cyclesBox.value,
      mode: selectedMode,
      hardChallenge: selectedHardChallenge,
    });
    el.setupError.classList.add("hidden");
    applySnapshot(snap);
  } catch (err) {
    el.setupError.textContent = String(err);
    el.setupError.classList.remove("hidden");
  }
}

function pushUnifiedAppearance(scaleEl, scaleValEl, opacityEl, opacityValEl, borderlessEl, clickThroughEl, isSetup, source) {
  let opacity = Number(opacityEl.value) / 100;
  let borderless = borderlessEl.checked;

  // Combined control: toggling borderless ON sets opacity to 0; toggling OFF restores previous non-zero opacity.
  if (source === "borderless") {
    if (borderless) {
      if (opacity > 0.02) lastNonZeroOpacity = opacity;
      opacity = 0;
      opacityEl.value = "0";
    } else {
      opacity = lastNonZeroOpacity > 0.05 ? lastNonZeroOpacity : 0.96;
      opacityEl.value = String(Math.round(opacity * 100));
    }
  } else if (source === "opacity") {
    borderless = opacity <= 0.02;
    borderlessEl.checked = borderless;
  }

  const scale = Number(scaleEl.value) / 100;
  scaleValEl.textContent = `${scaleEl.value}%`;
  opacityValEl.textContent = `${opacityEl.value}%`;

  invoke("set_appearance", {
    scale,
    opacity,
    borderless,
    clickThrough: clickThroughEl.checked,
    mode: isSetup ? selectedMode : null,
    hardChallenge: isSetup ? selectedHardChallenge : null,
  }).then(applySnapshot);
}

function extractPhysicalKey(e) {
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

// Drag window
document.addEventListener("mousedown", (e) => {
  if (e.button !== 0 || !lastSnap || lastSnap.view === "rest") return;
  if (e.target.closest("button, input, label, .resize-grip")) return;
  getCurrentWindow().startDragging().catch(() => {});
});

// Corner drag resize
let resizing = false;
let resizeStartX = 0;
let resizeStartY = 0;
let resizeStartScale = 1.0;

el.resizeGrip.addEventListener("mousedown", (e) => {
  if (e.button !== 0 || !lastSnap) return;
  e.preventDefault();
  e.stopPropagation();
  resizing = true;
  resizeStartX = e.screenX;
  resizeStartY = e.screenY;
  resizeStartScale = lastSnap.widgetScale;
});

window.addEventListener("mousemove", (e) => {
  if (!resizing || !lastSnap) return;
  const dx = resizeStartX - e.screenX;
  const dy = e.screenY - resizeStartY;
  const delta = (dx + dy) / 200;
  const nextScale = Math.min(1.8, Math.max(0.75, Math.round((resizeStartScale + delta) * 20) / 20));
  if (Math.abs(nextScale - lastSnap.widgetScale) >= 0.04) {
    invoke("set_appearance", {
      scale: nextScale,
      opacity: lastSnap.widgetOpacity,
      borderless: lastSnap.borderless,
      clickThrough: lastSnap.clickThrough,
      mode: null,
      hardChallenge: null,
    }).then(applySnapshot);
  }
});

window.addEventListener("mouseup", () => {
  resizing = false;
});

// Keyboard shortcuts
document.addEventListener("keydown", async (e) => {
  if (!lastSnap) return;
  if (lastSnap.challenge.active) return;

  if (lastSnap.view === "setup") {
    if (e.key === "Enter") {
      e.preventDefault();
      await handleStartSession();
    }
    return;
  }

  if (lastSnap.editorOpen) {
    if (e.key === "Escape") {
      applySnapshot(await invoke("set_editor_open", { open: false }));
    }
    return;
  }

  if (e.code === "Space") {
    if (lastSnap.view === "work" || (lastSnap.view === "rest" && lastSnap.mode === "normal")) {
      e.preventDefault();
      applySnapshot(await invoke("toggle_pause"));
    }
    return;
  }

  const ch = extractPhysicalKey(e);
  if (ch) {
    e.preventDefault();
    await invoke("typed_key", { key: ch });
  }
});

// Setup bindings
el.modeNormalBtn.addEventListener("click", () => {
  selectedMode = "normal";
  updateSetupModeUI();
  pushUnifiedAppearance(el.setupScale, el.setupScaleVal, el.setupOpacity, el.setupOpacityVal, el.setupBorderless, el.setupClickThrough, true, "mode");
});
el.modeHardBtn.addEventListener("click", () => {
  selectedMode = "hard";
  updateSetupModeUI();
  pushUnifiedAppearance(el.setupScale, el.setupScaleVal, el.setupOpacity, el.setupOpacityVal, el.setupBorderless, el.setupClickThrough, true, "mode");
});
for (const btn of el.hardChallengePicker.querySelectorAll(".ch-chip")) {
  btn.addEventListener("click", () => {
    selectedHardChallenge = btn.dataset.challenge;
    updateSetupModeUI();
    pushUnifiedAppearance(el.setupScale, el.setupScaleVal, el.setupOpacity, el.setupOpacityVal, el.setupBorderless, el.setupClickThrough, true, "mode");
  });
}

el.setupScale.addEventListener("input", () => pushUnifiedAppearance(el.setupScale, el.setupScaleVal, el.setupOpacity, el.setupOpacityVal, el.setupBorderless, el.setupClickThrough, true, "scale"));
el.setupOpacity.addEventListener("input", () => pushUnifiedAppearance(el.setupScale, el.setupScaleVal, el.setupOpacity, el.setupOpacityVal, el.setupBorderless, el.setupClickThrough, true, "opacity"));
el.setupBorderless.addEventListener("change", () => pushUnifiedAppearance(el.setupScale, el.setupScaleVal, el.setupOpacity, el.setupOpacityVal, el.setupBorderless, el.setupClickThrough, true, "borderless"));
el.setupClickThrough.addEventListener("change", () => pushUnifiedAppearance(el.setupScale, el.setupScaleVal, el.setupOpacity, el.setupOpacityVal, el.setupBorderless, el.setupClickThrough, true, "click"));

el.startBtn.addEventListener("click", handleStartSession);
el.closeBtn.addEventListener("click", () => invoke("quit_app"));

// Work widget bindings
el.pauseBtn.addEventListener("click", async () => applySnapshot(await invoke("toggle_pause")));
el.wSkipBtn.addEventListener("click", async () => applySnapshot(await invoke("skip_phase")));
el.stopBtn.addEventListener("click", async () => applySnapshot(await invoke("stop_session")));
el.editBtn.addEventListener("click", async () => applySnapshot(await invoke("set_editor_open", { open: true })));
el.editorCloseBtn.addEventListener("click", async () => applySnapshot(await invoke("set_editor_open", { open: false })));
el.wPlus5Btn.addEventListener("click", async () => applySnapshot(await invoke("adjust_remaining", { deltaSecs: 300 })));
el.edPlus5Btn.addEventListener("click", async () => applySnapshot(await invoke("adjust_remaining", { deltaSecs: 300 })));
el.wEmergencyBtn.addEventListener("click", async () => applySnapshot(await invoke("open_hard_challenge")));

for (const btn of document.querySelectorAll(".delta-btn")) {
  btn.addEventListener("click", async () => {
    const deltaSecs = Number(btn.dataset.delta);
    const snap = await invoke("adjust_remaining", { deltaSecs });
    el.edRemBox.value = String(Math.max(1, Math.ceil(snap.remainingSecs / 60)));
    applySnapshot(snap);
  });
}

el.edApplyBtn.addEventListener("click", async () => {
  try {
    const snap = await invoke("update_live_config", {
      remainingMins: el.edRemBox.value,
      work: el.edWorkBox.value,
      breakMin: el.edBreakBox.value,
      cycles: el.edCyclesBox.value,
    });
    el.edError.classList.add("hidden");
    applySnapshot(snap);
  } catch (err) {
    el.edError.textContent = String(err);
    el.edError.classList.remove("hidden");
  }
});

el.edScale.addEventListener("input", () => pushUnifiedAppearance(el.edScale, el.edScaleVal, el.edOpacity, el.edOpacityVal, el.edBorderless, el.edClickThrough, false, "scale"));
el.edOpacity.addEventListener("input", () => pushUnifiedAppearance(el.edScale, el.edScaleVal, el.edOpacity, el.edOpacityVal, el.edBorderless, el.edClickThrough, false, "opacity"));
el.edBorderless.addEventListener("change", () => pushUnifiedAppearance(el.edScale, el.edScaleVal, el.edOpacity, el.edOpacityVal, el.edBorderless, el.edClickThrough, false, "borderless"));
el.edClickThrough.addEventListener("change", () => pushUnifiedAppearance(el.edScale, el.edScaleVal, el.edOpacity, el.edOpacityVal, el.edBorderless, el.edClickThrough, false, "click"));

// Rest lock screen bindings
el.lPauseBtn.addEventListener("click", async () => applySnapshot(await invoke("toggle_pause")));
el.lSkipBtn.addEventListener("click", async () => applySnapshot(await invoke("skip_phase")));
el.lStopBtn.addEventListener("click", async () => applySnapshot(await invoke("stop_session")));
el.lEmergencyBtn.addEventListener("click", async () => applySnapshot(await invoke("open_hard_challenge")));

window.addEventListener("DOMContentLoaded", async () => {
  if (IS_SECONDARY) {
    el.setupPanel.classList.add("hidden");
    el.widgetPanel.classList.add("hidden");
    el.lockPanel.classList.remove("hidden");
    el.lControls.classList.add("hidden");
    el.lEmergencyBtn.classList.add("hidden");
    el.lHint.classList.add("hidden");
    secondaryWallpaperLoaded = true;
    refreshWallpaperIfNeeded();
    await listen("state-updated", (event) => {
      applySnapshot(event.payload);
    });
    const snap = await invoke("get_snapshot");
    applySnapshot(snap);
    return;
  }

  buildPresets();
  await listen("state-updated", (event) => {
    applySnapshot(event.payload);
  });
  const snap = await invoke("init_window");
  applySnapshot(snap);
});

// 0. Dark / Light Theme Toggle (persisted)
(() => {
  const btn = document.getElementById('theme-toggle');
  const apply = (theme) => {
    if (theme === 'light') {
      document.documentElement.dataset.theme = 'light';
      if (btn) btn.textContent = '☾';
    } else {
      delete document.documentElement.dataset.theme;
      if (btn) btn.textContent = '☀';
    }
  };
  try {
    apply(localStorage.getItem('wit.site.theme') || 'dark');
  } catch {
    apply('dark');
  }
  btn?.addEventListener('click', () => {
    const next = document.documentElement.dataset.theme === 'light' ? 'dark' : 'light';
    apply(next);
    try { localStorage.setItem('wit.site.theme', next); } catch {}
  });
})();

// 1. Live GitHub Star Count
fetch('https://api.github.com/repos/TinToSer/wit')
  .then((r) => (r.ok ? r.json() : null))
  .then((d) => {
    const el = document.getElementById('gh-stars');
    if (el && d && typeof d.stargazers_count === 'number') {
      el.textContent = `★ ${d.stargazers_count.toLocaleString()}`;
    }
  })
  .catch(() => {});

// 2. Subtle Animated Git Commit-Graph Canvas Background
(() => {
  const canvas = document.getElementById('bg-graph');
  if (!canvas) return;
  const ctx = canvas.getContext('2d');
  const colors = ['#38bdf8', '#a78bfa', '#34d399', '#fbbf24'];
  let w = 0, h = 0, t = 0;

  function resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    w = window.innerWidth;
    h = window.innerHeight;
    canvas.width = w * dpr;
    canvas.height = h * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }
  resize();
  window.addEventListener('resize', resize);

  function frame() {
    ctx.clearRect(0, 0, w, h);
    t += 0.004;
    const lanes = 4;
    for (let i = 0; i < lanes; i++) {
      const baseX = (w / (lanes + 1)) * (i + 1);
      ctx.strokeStyle = colors[i];
      ctx.globalAlpha = 0.22;
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      for (let y = 0; y <= h; y += 28) {
        const wave = Math.sin(y * 0.005 + t * (1 + i * 0.25) + i * 1.4) * 34;
        if (y === 0) ctx.moveTo(baseX + wave, y);
        else ctx.lineTo(baseX + wave, y);
      }
      ctx.stroke();

      // Glowing commit nodes gliding along branch curves
      for (let n = 0; n < 3; n++) {
        const ny = ((t * 90 + n * (h / 3) + i * 110) % (h + 60)) - 30;
        const nx = baseX + Math.sin(ny * 0.005 + t * (1 + i * 0.25) + i * 1.4) * 34;
        ctx.globalAlpha = 0.7;
        ctx.fillStyle = colors[i];
        ctx.beginPath();
        ctx.arc(nx, ny, 3.6, 0, Math.PI * 2);
        ctx.fill();
      }
    }
    ctx.globalAlpha = 1;
    requestAnimationFrame(frame);
  }
  if (!window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
    requestAnimationFrame(frame);
  }
})();

// 3. Interactive Demo #1 — Clone Mode Toggle Simulator
(() => {
  const thumb = document.getElementById('clone-thumb');
  const btnTree = document.getElementById('btn-tree-only');
  const btnFull = document.getElementById('btn-full-data');
  const chkTreeless = document.getElementById('chk-treeless');
  const treelessWrap = document.getElementById('treeless-wrap');
  const cmdEl = document.getElementById('clone-cmd');
  const dlEl = document.getElementById('clone-dl');
  const timeEl = document.getElementById('clone-time');
  const ramEl = document.getElementById('clone-ram');
  const descEl = document.getElementById('clone-mode-desc');
  const barEl = document.getElementById('clone-bar');

  let mode = 'tree';

  function update() {
    const treeless = chkTreeless.checked;
    if (mode === 'tree') {
      thumb.classList.remove('full');
      btnTree.classList.add('active');
      btnFull.classList.remove('active');
      treelessWrap.style.opacity = '1';
      chkTreeless.disabled = false;
      cmdEl.textContent = `git clone --progress --filter=${treeless ? 'tree:0' : 'blob:none'} https://github.com/org/monorepo.git`;
      dlEl.textContent = treeless ? '4.2 MB' : '14 MB';
      timeEl.textContent = treeless ? '0.9 sec' : '1.8 sec';
      ramEl.textContent = treeless ? '24 MB' : '28 MB';
      descEl.textContent = treeless
        ? 'Ultra-light treeless partial clone · trees & blobs fetched transparently on demand'
        : 'Commit graph & directory trees ready immediately · blobs fetched lazily on open';
      barEl.style.width = treeless ? '6%' : '14%';
    } else {
      thumb.classList.add('full');
      btnFull.classList.add('active');
      btnTree.classList.remove('active');
      treelessWrap.style.opacity = '0.4';
      chkTreeless.disabled = true;
      cmdEl.textContent = 'git clone --progress https://github.com/org/monorepo.git';
      dlEl.textContent = '2.4 GB';
      timeEl.textContent = '48.2 sec';
      ramEl.textContent = '62 MB';
      descEl.textContent = 'Complete offline repository copy · all commits, trees, and file blobs stored locally';
      barEl.style.width = '100%';
    }
  }

  btnTree.addEventListener('click', () => { mode = 'tree'; update(); });
  btnFull.addEventListener('click', () => { mode = 'full'; update(); });
  chkTreeless.addEventListener('change', update);
  update();
})();

// 4. Interactive Demo #2 — Comparator Playground Tabs & Swipe Slider
(() => {
  const tabs = document.querySelectorAll('.pg-tab');
  const panes = document.querySelectorAll('.pg-pane');
  tabs.forEach((btn) => {
    btn.addEventListener('click', () => {
      tabs.forEach((b) => b.classList.remove('active'));
      panes.forEach((p) => p.classList.remove('active'));
      btn.classList.add('active');
      document.getElementById(`pg-${btn.dataset.pg}`)?.classList.add('active');
    });
  });

  const swipeBox = document.getElementById('swipe-box');
  const range = document.getElementById('swipe-range');
  const beforeLayer = document.getElementById('before-layer');
  const divider = document.getElementById('swipe-divider');
  if (swipeBox && range && beforeLayer && divider) {
    const applySwipe = (pct) => {
      const v = Math.max(2, Math.min(98, pct));
      beforeLayer.style.clipPath = `inset(0 ${100 - v}% 0 0)`;
      divider.style.left = `${v}%`;
      range.value = String(Math.round(v));
    };

    range.addEventListener('input', () => applySwipe(Number(range.value)));

    let dragging = false;
    const updateFromClientX = (clientX) => {
      const rect = swipeBox.getBoundingClientRect();
      if (rect.width <= 0) return;
      applySwipe(((clientX - rect.left) / rect.width) * 100);
    };

    swipeBox.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      dragging = true;
      swipeBox.classList.add('dragging');
      swipeBox.setPointerCapture(e.pointerId);
      updateFromClientX(e.clientX);
    });
    swipeBox.addEventListener('pointermove', (e) => {
      if (!dragging) return;
      updateFromClientX(e.clientX);
    });
    const endSwipe = () => {
      dragging = false;
      swipeBox.classList.remove('dragging');
    };
    swipeBox.addEventListener('pointerup', endSwipe);
    swipeBox.addEventListener('pointercancel', endSwipe);
  }
})();

// 5. Interactive Demo #3 — Automation & AI Workflow Simulator
(() => {
  const scenarios = {
    sql: {
      trigger: ['Auto-Fetch Remote', 'origin/release/v2.4 · new commit 9f3c2a1'],
      match: ['Diff Regex + File Globs', 'migrations/*.sql · /(?i)DROP TABLE/'],
      action: ['External Script + Email', 'python audit.py {{branch}} {{commit.sha}}'],
      steps: [
        '[00:00.12] ⚡ Automation Daemon: git fetch --quiet origin (detected 1 new commit on release/v2.4)',
        '[00:00.19] 🔍 Matcher PASSED: branch `origin/release/v2.4` matches `release/*`, file `migrations/014_cleanup.sql` matches `*.sql`',
        '[00:00.21] 🎯 Diff Pattern Hit: `+ DROP TABLE legacy_sessions;` matched `/(?i)DROP TABLE/`',
        '[00:00.24] ▶ Spawning safe argv: ["python", "scripts/db_guard.py", "origin/release/v2.4", "9f3c2a1", "migrations/014_cleanup.sql"]',
        '[00:00.68] ✅ External Program exited 0: "Guard check logged & Slack alert dispatched"',
        '[00:00.91] 📧 SMTP Alert sent to dba-team@company.com · Run recorded in SQLite (790 ms total)',
      ],
    },
    ai: {
      trigger: ['Auto-Fetch Remote', 'origin/main · new commit 4b81e0c'],
      match: ['Branch + Path Glob', 'main · src/auth/**/*.rs'],
      action: ['AI Agent Reviewer', 'Ollama / Gemini / Claude / CLI Agent'],
      steps: [
        '[00:00.09] ⚡ Automation Daemon: new commit 4b81e0c detected on origin/main (author: alex@dev.io)',
        '[00:00.14] 🔍 Matcher PASSED: `src/auth/token.rs` matched `src/auth/**/*.rs`',
        '[00:00.18] 🤖 Invoking AI Agent (`AI Security Auditor` via Gemini / Local Ollama) with 142-line diff...',
        '[00:01.45] 📝 AI Review Summary [WARNING]: "Constant-time comparison recommended on line 48 (`verify_hmac`)."',
        '[00:01.47] 📌 Saved inline AI Annotation pinned to commit 4b81e0c in wit Commit Graph!',
      ],
    },
    macro: {
      trigger: ['Manual 1-Click Macro', 'Shortcut Ctrl+Shift+M · main @ HEAD'],
      match: ['Immediate Execution', 'Workspace checks & build verification'],
      action: ['Git Action + Program + Notify', 'cargo test + live desktop toast'],
      steps: [
        '[00:00.01] ⚡ Manual Macro triggered on repository `wit` (branch: main)',
        '[00:00.05] ▶ Git Action: `git status --short` -> working tree clean',
        '[00:00.12] ▶ External Program: `cargo test --workspace` -> 5 passed, 0 failed',
        '[00:00.94] 🔔 Live UI Notification: "All checks green on main @ a91f02d!"',
      ],
    },
  };

  let activeScen = 'sql';
  const scenBtns = document.querySelectorAll('.scen-btn');
  const runBtn = document.getElementById('run-sim-btn');
  const term = document.getElementById('sim-log');
  const n1 = document.getElementById('node-trigger');
  const n2 = document.getElementById('node-match');
  const n3 = document.getElementById('node-action');
  const a1 = document.getElementById('arrow-1');
  const a2 = document.getElementById('arrow-2');

  function setScenario(key) {
    activeScen = key;
    const s = scenarios[key];
    document.getElementById('lbl-trigger').textContent = s.trigger[0];
    document.getElementById('sub-trigger').textContent = s.trigger[1];
    document.getElementById('lbl-match').textContent = s.match[0];
    document.getElementById('sub-match').textContent = s.match[1];
    document.getElementById('lbl-action').textContent = s.action[0];
    document.getElementById('sub-action').textContent = s.action[1];
    [n1, n2, n3, a1, a2].forEach((el) => el.classList.remove('lit'));
    term.textContent = 'Ready — click "▶ Simulate Event" to watch the live pipeline execute.';
  }

  scenBtns.forEach((b) => {
    b.addEventListener('click', () => {
      scenBtns.forEach((x) => x.classList.remove('active'));
      b.classList.add('active');
      setScenario(b.dataset.scen);
    });
  });

  let timers = [];
  runBtn.addEventListener('click', () => {
    timers.forEach(clearTimeout);
    timers = [];
    [n1, n2, n3, a1, a2].forEach((el) => el.classList.remove('lit'));
    term.textContent = '';
    const steps = scenarios[activeScen].steps;
    steps.forEach((line, idx) => {
      const tm = setTimeout(() => {
        if (idx === 0) n1.classList.add('lit');
        if (idx === 1) { a1.classList.add('lit'); n2.classList.add('lit'); }
        if (idx === 2 || idx === 3) { a2.classList.add('lit'); n3.classList.add('lit'); }
        term.textContent += (idx > 0 ? '\n' : '') + line;
      }, idx * 320);
      timers.push(tm);
    });
  });
})();

// 6. Quickstart OS Switcher & Copy Button
(() => {
  const snippets = {
    unix: `git clone https://github.com/TinToSer/wit.git && cd wit
cd web && npm install && npm run build && cd ..
cargo build --release
./target/release/wit --port 4747 --repo .`,
    win: `git clone https://github.com/TinToSer/wit.git; Set-Location wit
Set-Location web; npm install; npm run build; Set-Location ..
cargo build --release
.\\target\\release\\wit.exe --port 4747 --repo .`,
  };
  const osTabs = document.querySelectorAll('.os-tab');
  const codeEl = document.getElementById('qs-code');
  const copyBtn = document.getElementById('copy-qs');
  let cur = 'unix';

  osTabs.forEach((t) => {
    t.addEventListener('click', () => {
      osTabs.forEach((x) => x.classList.remove('active'));
      t.classList.add('active');
      cur = t.dataset.os;
      codeEl.textContent = snippets[cur];
    });
  });

  copyBtn.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(snippets[cur]);
      copyBtn.textContent = 'Copied ✓';
      setTimeout(() => (copyBtn.textContent = 'Copy'), 1800);
    } catch {}
  });
})();

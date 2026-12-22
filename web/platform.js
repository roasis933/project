// ブラウザAPIとの境界。Rust から window.em.* として呼ぶ。学習ロジックはここに置かない。
(() => {
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");

  // ---- 履歴（IndexedDB）。回答1件が1レコードの追記ログ ----
  let dbp;
  const db = () =>
    (dbp ??= new Promise((ok, ng) => {
      const r = indexedDB.open("engineer-mastery", 1);
      r.onupgradeneeded = () => r.result.createObjectStore("events", { keyPath: "k" });
      r.onsuccess = () => {
        r.result.onclose = () => (dbp = undefined);
        ok(r.result);
      };
      r.onerror = () => {
        dbp = undefined;
        ng(r.error);
      };
    }));
  const run = async (mode, f) => {
    const tx = (await db()).transaction("events", mode);
    const req = f(tx.objectStore("events"));
    return new Promise((ok, ng) => {
      tx.oncomplete = () => ok(req?.result);
      tx.onerror = tx.onabort = () => ng(tx.error);
    });
  };

  // ---- 音。音源ファイルを持たず、その場で合成する ----
  let ctx;
  const audio = () => {
    ctx ??= new (window.AudioContext || window.webkitAudioContext)();
    if (ctx.state !== "running") ctx.resume().catch(() => {});
    return ctx;
  };
  const SCALE = [0, 2, 4, 7, 9, 12, 14, 16];
  const hz = (n) => 392 * 2 ** (n / 12);
  const tone = (at, f, len, vol, type = "triangle", to = f) => {
    const a = ctx, t = a.currentTime + at;
    const o = a.createOscillator(), g = a.createGain();
    o.type = type;
    o.frequency.setValueAtTime(f, t);
    if (to !== f) o.frequency.exponentialRampToValueAtTime(to, t + len);
    g.gain.setValueAtTime(0.0001, t);
    g.gain.exponentialRampToValueAtTime(vol, t + 0.006);
    g.gain.exponentialRampToValueAtTime(0.0001, t + len);
    o.connect(g).connect(a.destination);
    o.start(t);
    o.stop(t + len + 0.02);
  };
  const SFX = {
    press: () => tone(0, 180, 0.05, 0.12, "sine", 120),
    // 自己評価の内容で気持ちよさに差をつけない。差をつけると申告が甘くなる。
    rate: (n) => {
      const k = SCALE[n % SCALE.length];
      tone(0, hz(k - 12), 0.09, 0.16);
      tone(0.045, hz(k), 0.12, 0.1, "sine");
    },
    open: () => {
      tone(0, 150, 0.09, 0.22, "sine", 90);
      tone(0.05, hz(7), 0.16, 0.13);
      tone(0.11, hz(12), 0.26, 0.11);
    },
    link: (n) => tone(0, hz(SCALE[(n + 3) % SCALE.length] + 12), 0.22, 0.07, "sine"),
    stage: () => [0, 4, 7, 12].forEach((k, i) => tone(0.09 + i * 0.07, hz(k), 0.3, 0.11)),
    complete: () =>
      [0, 7, 12, 16, 19].forEach((k, i) => tone(i * 0.08, hz(k), 0.5, 0.1, i % 2 ? "sine" : "triangle")),
  };

  // ---- フォーカス ----
  let opener;
  document.addEventListener("focusin", (e) => {
    if (!e.target.closest(".drawer, .finale")) opener = e.target;
  });
  // マウスや指で押したボタンにフォーカスを残すと、次の Space がそのボタンを押し直してしまう
  document.addEventListener("click", (e) => {
    if (e.detail > 0 && document.activeElement?.closest("nav, .drawer, .chip, .more")) {
      document.activeElement.blur();
      opener = undefined;
    }
  });

  window.em = {
    load: () => run("readonly", (s) => s.getAll()).then((r) => JSON.stringify(r.sort((a, b) => a.t - b.t))),
    put: (json) => run("readwrite", (s) => void JSON.parse(json).forEach((e) => s.put(e))),
    del: (k) => run("readwrite", (s) => s.delete(k)),
    persist: () => void navigator.storage?.persist?.().catch(() => {}),

    get: (k) => {
      try {
        return localStorage.getItem(k);
      } catch {
        return null;
      }
    },
    set: (k, v) => {
      try {
        localStorage.setItem(k, v);
      } catch {}
    },

    sfx: (name, n) => {
      try {
        audio();
        SFX[name](n);
      } catch {}
    },
    focus: (selector) =>
      requestAnimationFrame(() => document.querySelector(selector)?.focus({ preventScroll: true })),
    refocus: () => requestAnimationFrame(() => opener?.isConnected && opener.focus({ preventScroll: true })),
    buzz: (ms) => void navigator.vibrate?.(ms),
    reduced: () => reduced.matches,

    save: (name, text) => {
      const a = document.createElement("a");
      a.href = URL.createObjectURL(new Blob([text], { type: "application/json" }));
      a.download = name;
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 60000);
    },
    pick: () =>
      new Promise((ok, ng) => {
        const i = document.createElement("input");
        i.type = "file";
        i.accept = "application/json,.json";
        i.onchange = () => i.files[0].text().then(ok, ng);
        i.oncancel = () => ok("");
        i.click();
      }),
    ready: () => document.getElementById("boot")?.remove(),
  };

  if ("serviceWorker" in navigator && !["localhost", "127.0.0.1"].includes(location.hostname))
    addEventListener("load", () => navigator.serviceWorker.register("sw.js").catch(() => {}));
})();
